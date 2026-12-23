//! DATA-MATRIX-CODE nach ISO/IEC 16022 (ECC 200), quadratisch von 10 × 10 bis 132 × 132 Punkten. Eigene Umsetzung.
//!
//! Text wird im ASCII-Verfahren verpackt (zwei Ziffern in einem Wort). Umlaute gehen als Latin-1 ohne Zusatz, alles andere
//! als UTF-8 mit Kennung (ECI 26). Fehlerkorrektur: Reed-Solomon über GF(256) mit 0x12D, Nullstellen α¹ … αⁿ.
//! Die Umrisse macht `qrencode::qr_outlines` wie beim QR-Code.

/// Größe mit Rand, Datenfelder je Seite, Datenwörter, Fehlerwörter, Blöcke
const SIZES: [(usize, usize, usize, usize, usize); 23] = [
    (10, 1, 3, 5, 1),
    (12, 1, 5, 7, 1),
    (14, 1, 8, 10, 1),
    (16, 1, 12, 12, 1),
    (18, 1, 18, 14, 1),
    (20, 1, 22, 18, 1),
    (22, 1, 30, 20, 1),
    (24, 1, 36, 24, 1),
    (26, 1, 44, 28, 1),
    (32, 2, 62, 36, 1),
    (36, 2, 86, 42, 1),
    (40, 2, 114, 48, 1),
    (44, 2, 144, 56, 1),
    (48, 2, 174, 68, 1),
    (52, 2, 204, 84, 2),
    (64, 4, 280, 112, 2),
    (72, 4, 368, 144, 4),
    (80, 4, 456, 192, 4),
    (88, 4, 576, 224, 4),
    (96, 4, 696, 272, 4),
    (104, 4, 816, 336, 6),
    (120, 6, 1050, 408, 6),
    (132, 6, 1304, 496, 8),
];

fn mul(a: u8, b: u8) -> u8 {
    let (mut a, mut b, mut z) = (a as u16, b, 0u16);
    while b > 0 {
        if b & 1 == 1 {
            z ^= a;
        }
        a <<= 1;
        if a & 0x100 != 0 {
            a ^= 0x12d;
        }
        b >>= 1;
    }
    z as u8
}
/// Fehlerwörter zu einem Block
fn check_words(data: &[u8], n: usize) -> Vec<u8> {
    let mut gen = vec![1u8];
    let mut root = 1u8;
    for _ in 0..n {
        root = mul(root, 2);
        let mut next = vec![0u8; gen.len() + 1];
        for (i, g) in gen.iter().enumerate() {
            next[i] ^= *g;
            next[i + 1] ^= mul(*g, root);
        }
        gen = next;
    }
    let mut rest = vec![0u8; n];
    for d in data {
        let k = d ^ rest[0];
        rest.rotate_left(1);
        rest[n - 1] = 0;
        for (r, g) in rest.iter_mut().zip(&gen[1..]) {
            *r ^= mul(*g, k);
        }
    }
    rest
}

fn words(text: &str) -> Vec<u8> {
    let latin: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(c as u32).ok()).collect();
    let (mut out, bytes) = match latin {
        Some(b) => (vec![], b),
        None => (vec![241, 27], text.as_bytes().to_vec()),
    };
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match bytes.get(i + 1) {
            Some(c) if b.is_ascii_digit() && c.is_ascii_digit() => {
                out.push(130 + (b - b'0') * 10 + (c - b'0'));
                i += 1;
            }
            _ if b < 128 => out.push(b + 1),
            _ => out.extend([235, b - 127]),
        }
        i += 1;
    }
    out
}

/// Plätze der Bits im Datenfeld n × n: je Stelle (Wort, Bit 7 … 0); None = unten rechts frei
fn places(n: i32) -> Vec<Option<(usize, u8)>> {
    let mut m: Vec<Option<(usize, u8)>> = vec![None; (n * n) as usize];
    let put = |m: &mut Vec<Option<(usize, u8)>>, w: usize, spots: [[i32; 2]; 8]| {
        for (k, [mut r, mut c]) in spots.into_iter().enumerate() {
            // über den Rand hinaus geht es versetzt auf der anderen Seite weiter
            if r < 0 {
                r += n;
                c += 4 - (n + 4) % 8;
            }
            if c < 0 {
                c += n;
                r += 4 - (n + 4) % 8;
            }
            m[(r * n + c) as usize] = Some((w, 7 - k as u8));
        }
    };
    let block = |r: i32, c: i32| [[r - 2, c - 2], [r - 2, c - 1], [r - 1, c - 2], [r - 1, c - 1], [r - 1, c], [r, c - 2], [r, c - 1], [r, c]];
    let e = n - 1;
    let (mut w, mut r, mut c) = (0, 4, 0);
    while r < n || c < n {
        // vier Sonderformen in den Ecken
        let corner = if r == n && c == 0 {
            Some([[e, 0], [e, 1], [e, 2], [0, n - 2], [0, e], [1, e], [2, e], [3, e]])
        } else if r == n - 2 && c == 0 && n % 8 == 4 {
            Some([[n - 3, 0], [n - 2, 0], [e, 0], [0, n - 2], [0, e], [1, e], [2, e], [3, e]])
        } else if r == n - 2 && c == 0 && n % 4 != 0 {
            Some([[n - 3, 0], [n - 2, 0], [e, 0], [0, n - 4], [0, n - 3], [0, n - 2], [0, e], [1, e]])
        } else if r == n + 4 && c == 2 && n % 8 == 0 {
            Some([[e, 0], [e, e], [0, n - 3], [0, n - 2], [0, e], [1, n - 3], [1, n - 2], [1, e]])
        } else {
            None
        };
        if let Some(s) = corner {
            put(&mut m, w, s);
            w += 1;
        }
        // schräg nach oben rechts, dann nach unten links
        while r >= 0 && c < n {
            if r < n && c >= 0 && m[(r * n + c) as usize].is_none() {
                put(&mut m, w, block(r, c));
                w += 1;
            }
            (r, c) = (r - 2, c + 2);
        }
        (r, c) = (r + 1, c + 3);
        while r < n && c >= 0 {
            if r >= 0 && c < n && m[(r * n + c) as usize].is_none() {
                put(&mut m, w, block(r, c));
                w += 1;
            }
            (r, c) = (r + 2, c - 2);
        }
        (r, c) = (r + 3, c + 1);
    }
    m
}

/// Punkte des Codes, Zeile 0 oben; None = kein Text oder zu lang
pub fn encode(text: &str) -> Option<Vec<Vec<bool>>> {
    if text.is_empty() {
        return None;
    }
    let mut data = words(text);
    let &(size, fields, n, ecc, blocks) = SIZES.iter().find(|s| s.2 >= data.len())?;
    // auffüllen: 129, danach verwürfelt nach der Stelle
    if data.len() < n {
        data.push(129);
    }
    while data.len() < n {
        let v = 129 + (149 * (data.len() + 1)) % 253 + 1;
        data.push(if v > 254 { v - 254 } else { v } as u8);
    }
    // Blöcke ineinander verschränkt
    let mut all = data.clone();
    all.resize(n + ecc, 0);
    for b in 0..blocks {
        let part: Vec<u8> = data.iter().skip(b).step_by(blocks).copied().collect();
        for (i, v) in check_words(&part, ecc / blocks).into_iter().enumerate() {
            all[n + b + i * blocks] = v;
        }
    }
    let f = size / fields;
    let inner = f - 2;
    let side = inner * fields;
    let at = places(side as i32);
    let mut m = vec![vec![false; size]; size];
    for (r, row) in m.iter_mut().enumerate() {
        for (c, dot) in row.iter_mut().enumerate() {
            let (y, x) = (r % f, c % f);
            *dot = if x == 0 || y == f - 1 {
                true
            } else if y == 0 {
                x % 2 == 0
            } else if x == f - 1 {
                y % 2 == 1
            } else {
                let (dy, dx) = (r / f * inner + y - 1, c / f * inner + x - 1);
                match at[dy * side + dx] {
                    Some((w, bit)) => all.get(w).is_some_and(|v| v >> bit & 1 == 1),
                    // die zwei Ecken ganz unten rechts, die kein Wort trifft: Schachbrett
                    None => dy == dx,
                }
            };
        }
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_words_from_the_standard() {
        // Beispiel der Norm: „123456“ → 142 164 186, dazu 114 25 5 88 102
        assert_eq!(words("123456"), [142, 164, 186]);
        assert_eq!(check_words(&[142, 164, 186], 5), [114, 25, 5, 88, 102]);
        assert_eq!(words("A1b"), [66, 50, 99]);
        // ü = 0xFC in Latin-1; € nur mit Kennung für UTF-8
        assert_eq!(words("ü"), [235, 125]);
        assert_eq!(words("€")[..4], [241, 27, 235, 99]);
    }

    #[test]
    fn every_place_is_used_once() {
        for (size, fields, n, ecc, _) in SIZES {
            let side = size - 2 * fields;
            let p = places(side as i32);
            let mut seen = vec![0u8; n + ecc];
            for (w, bit) in p.iter().flatten() {
                assert_eq!(seen[*w] & (1 << bit), 0, "{size}");
                seen[*w] |= 1 << bit;
            }
            assert!(seen.iter().all(|s| *s == 255), "{size}");
            assert_eq!(p.iter().filter(|v| v.is_none()).count(), side * side - 8 * (n + ecc), "{size}");
        }
    }

    #[test]
    fn frame_and_size_follow_the_text() {
        let m = encode("123456").unwrap();
        assert_eq!(m.len(), 10);
        assert!(m.iter().all(|r| r[0]) && m[9].iter().all(|v| *v));
        assert_eq!(m[0], [true, false, true, false, true, false, true, false, true, false]);
        assert_eq!(m.iter().map(|r| r[9]).collect::<Vec<_>>(), [false, true, false, true, false, true, false, true, false, true]);
        assert_eq!(encode(&"x".repeat(45)).unwrap().len(), 32);
        assert_eq!(encode(&"7".repeat(2608)).unwrap().len(), 132);
        assert!(encode(&"7".repeat(2609)).is_none() && encode("").is_none());
    }
}
