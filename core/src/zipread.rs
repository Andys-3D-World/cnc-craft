//! ZIP LESEN FÜR DAS FENSTER (Schriften als ZIP, Platinen-ZIP): Inhaltsverzeichnis und ausgewählte Dateien entpacken,
//! mit Grenzen für Anzahl und Größe – eine präparierte Datei darf den Speicher nicht füllen.
//!
//! Früher src/zipRead.ts (unzipFiles); gleiche Regeln: verschlüsselte Einträge und Ordner zählen nicht, kaputte oder zu
//! große Einträge werden übersprungen, nur „gespeichert“ (0) und „Deflate“ (8). Wird es zusammen zu viel: Fehler "too-big".
//! Ohne Inhaltsverzeichnis: Fehler "zip-invalid".

use flate2::{Decompress, FlushDecompress, Status};

fn u16_at(z: &[u8], i: usize) -> Option<u16> {
    z.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(z: &[u8], i: usize) -> Option<u32> {
    z.get(i..i + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Ein Eintrag im Inhaltsverzeichnis
pub struct Item {
    pub name: String,
    /// nicht verschlüsselt und kein Ordner
    pub cand: bool,
    method: u16,
    size: usize,
    local: usize,
}

/// Inhaltsverzeichnis in seiner Reihenfolge
pub fn directory(z: &[u8]) -> Result<Vec<Item>, String> {
    let mut eocd = None;
    if z.len() >= 22 {
        let lo = z.len().saturating_sub(65557);
        for i in (lo..=z.len() - 22).rev() {
            if u32_at(z, i) == Some(0x06054b50) {
                eocd = Some(i);
                break;
            }
        }
    }
    let eocd = eocd.ok_or("zip-invalid")?;
    let n = u16_at(z, eocd + 10).unwrap_or(0) as usize;
    let mut p = u32_at(z, eocd + 16).unwrap_or(0) as usize;
    let mut out = vec![];
    for _ in 0..n {
        if p + 46 > z.len() || u32_at(z, p) != Some(0x02014b50) {
            break;
        }
        let flags = u16_at(z, p + 8).unwrap_or(0);
        let method = u16_at(z, p + 10).unwrap_or(0);
        let size = u32_at(z, p + 20).unwrap_or(0) as usize;
        let nl = u16_at(z, p + 28).unwrap_or(0) as usize;
        let local = u32_at(z, p + 42).unwrap_or(0) as usize;
        let raw = &z[(p + 46).min(z.len())..(p + 46 + nl).min(z.len())];
        let name = String::from_utf8_lossy(raw);
        // wie TextDecoder: ein BOM am Anfang fällt weg
        let name = name.strip_prefix('\u{feff}').unwrap_or(&name).to_string();
        p += 46 + nl + u16_at(z, p + 30).unwrap_or(0) as usize + u16_at(z, p + 32).unwrap_or(0) as usize;
        let cand = flags & 1 == 0 && !name.ends_with('/');
        out.push(Item { name, cand, method, size, local });
    }
    Ok(out)
}

/// Roh-Deflate entpacken, höchstens `max` Bytes (None = kaputt oder zu groß)
pub fn inflate_max(data: &[u8], max: usize) -> Option<Vec<u8>> {
    let mut d = Decompress::new(false);
    let mut out: Vec<u8> = Vec::with_capacity((data.len() * 4 + 1024).min(max.saturating_add(1)));
    loop {
        if out.len() == out.capacity() {
            if out.len() > max {
                return None;
            }
            out.reserve(out.len().max(1 << 16));
        }
        let before = (d.total_in(), d.total_out());
        let st = d.decompress_vec(&data[d.total_in() as usize..], &mut out, FlushDecompress::None).ok()?;
        if out.len() > max {
            return None;
        }
        if st == Status::StreamEnd {
            return Some(out);
        }
        if (d.total_in(), d.total_out()) == before && out.len() < out.capacity() {
            return None;
        }
    }
}

/// Die Einträge mit diesen Nummern (aus `directory`) entpacken, in ihrer Reihenfolge
pub fn files(z: &[u8], pick: &[usize], max_files: usize, max_file: usize, max_total: usize) -> Result<Vec<(String, Vec<u8>)>, String> {
    let items = directory(z)?;
    let mut out = vec![];
    let mut total = 0usize;
    for (k, it) in items.iter().enumerate() {
        if out.len() >= max_files {
            break;
        }
        if !it.cand || !pick.contains(&k) || it.local + 30 > z.len() || u32_at(z, it.local) != Some(0x04034b50) {
            continue;
        }
        let start = it.local + 30 + u16_at(z, it.local + 26).unwrap_or(0) as usize + u16_at(z, it.local + 28).unwrap_or(0) as usize;
        let raw = &z[start.min(z.len())..(start + it.size).min(z.len())];
        if raw.len() != it.size || it.size > max_file {
            continue;
        }
        let data = match it.method {
            0 => raw.to_vec(),
            8 => match inflate_max(raw, max_file) {
                Some(d) => d,
                None => continue,
            },
            _ => continue,
        };
        total += data.len();
        if total > max_total {
            return Err("too-big".into());
        }
        out.push((it.name.clone(), data));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// kleine ZIP-Datei bauen (gespeichert oder Deflate)
    fn zip(entries: &[(&str, &[u8], bool, u16)]) -> Vec<u8> {
        let mut z = vec![];
        let mut dir = vec![];
        for (name, data, deflate, flags) in entries {
            let body = if *deflate {
                let mut e = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
                std::io::Write::write_all(&mut e, data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let local = z.len() as u32;
            z.extend(0x04034b50u32.to_le_bytes());
            z.extend([20, 0]);
            z.extend(flags.to_le_bytes());
            z.extend((if *deflate { 8u16 } else { 0 }).to_le_bytes());
            z.extend([0; 8]);
            z.extend((body.len() as u32).to_le_bytes());
            z.extend((data.len() as u32).to_le_bytes());
            z.extend((name.len() as u16).to_le_bytes());
            z.extend([0, 0]);
            z.extend(name.as_bytes());
            z.extend(&body);
            dir.extend(0x02014b50u32.to_le_bytes());
            dir.extend([20, 0, 20, 0]);
            dir.extend(flags.to_le_bytes());
            dir.extend((if *deflate { 8u16 } else { 0 }).to_le_bytes());
            dir.extend([0; 8]);
            dir.extend((body.len() as u32).to_le_bytes());
            dir.extend((data.len() as u32).to_le_bytes());
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend([0; 12]);
            dir.extend(local.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let at = z.len() as u32;
        let n = entries.len() as u16;
        z.extend(&dir);
        z.extend(0x06054b50u32.to_le_bytes());
        z.extend([0, 0, 0, 0]);
        z.extend(n.to_le_bytes());
        z.extend(n.to_le_bytes());
        z.extend((dir.len() as u32).to_le_bytes());
        z.extend(at.to_le_bytes());
        z.extend([0, 0]);
        z
    }

    #[test]
    fn reads_stored_and_deflated_files_and_skips_the_rest() {
        let big = vec![b'a'; 5000];
        let z = zip(&[("a.ttf", b"ABC", false, 0), ("dir/", b"", false, 0), ("b.ttf", &big, true, 0), ("c.ttf", b"x", false, 1)]);
        let d = directory(&z).unwrap();
        assert_eq!(d.iter().map(|i| (i.name.as_str(), i.cand)).collect::<Vec<_>>(), vec![("a.ttf", true), ("dir/", false), ("b.ttf", true), ("c.ttf", false)]);
        let f = files(&z, &[0, 1, 2, 3], 10, 1 << 20, 1 << 20).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].0.as_str(), f[0].1.as_slice()), ("a.ttf", &b"ABC"[..]));
        assert_eq!(f[1].1, big);
        // zu groß ausgepackt: übersprungen; zusammen zu viel: Fehler
        assert_eq!(files(&z, &[2], 10, 4000, 1 << 20).unwrap().len(), 0);
        assert_eq!(files(&z, &[0, 2], 10, 1 << 20, 4000).unwrap_err(), "too-big");
        assert_eq!(files(&z, &[0, 2], 1, 1 << 20, 1 << 20).unwrap().len(), 1);
        assert_eq!(files(&z, &[2], 10, 1 << 20, 1 << 20).unwrap()[0].0, "b.ttf");
    }

    #[test]
    fn broken_files() {
        assert_eq!(directory(&[0u8; 50]).err().unwrap(), "zip-invalid");
        assert_eq!(directory(&[]).err().unwrap(), "zip-invalid");
        // Deflate, das sich aufbläht: bricht an der Grenze ab
        let bomb = vec![0u8; 10_000_000];
        let z = zip(&[("bomb.gbr", &bomb, true, 0)]);
        assert!(z.len() < 100_000);
        assert_eq!(files(&z, &[0], 10, 1 << 20, 1 << 30).unwrap().len(), 0);
        assert!(inflate_max(&[1, 2, 3], 100).is_none());
    }
}
