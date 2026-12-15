//! WOFF UND WOFF2 AUSPACKEN: macht aus einer gepackten Web-Schrift wieder eine normale TrueType-/OpenType-Datei, damit das
//! Text-Werkzeug sie zeichnen kann (die alte App überließ das dem Browser). WOFF = je Tabelle zlib (flate2, schon da),
//! WOFF2 = ein Brotli-Strom (brotli-decompressor: reines Rust, BSD-3-Clause/MIT) mit umgebauten Tabellen glyf/loca/hmtx,
//! die hier nach der W3C-Beschreibung (WOFF 2.0, Abschnitt 5) zurückgebaut werden. Schrift-Sammlungen (ttcf) gehen nicht.
//!
//! Die Dateien sind fremd: jeder Zugriff ist geprüft, die Größe begrenzt; passt etwas nicht, kommt None.
use std::borrow::Cow;
use std::io::Read;

/// größte ausgepackte Schrift
const MAX: usize = 64 * 1024 * 1024;

/// Schrift zum Zeichnen: WOFF/WOFF2 ausgepackt, alles andere unverändert
pub fn unpack(data: &[u8]) -> Option<Cow<'_, [u8]>> {
    match data.get(..4)? {
        b"wOFF" => woff1(data).map(Cow::Owned),
        b"wOF2" => woff2(data).map(Cow::Owned),
        _ => Some(Cow::Borrowed(data)),
    }
}

struct Rd<'a> {
    d: &'a [u8],
    at: usize,
}
impl<'a> Rd<'a> {
    fn new(d: &'a [u8]) -> Self {
        Rd { d, at: 0 }
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.d.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn len(&mut self) -> Option<usize> {
        self.u32().map(|v| v as usize)
    }
    /// UIntBase128
    fn base128(&mut self) -> Option<usize> {
        let mut v: u32 = 0;
        for i in 0..5 {
            let b = self.u8()?;
            if (i == 0 && b == 0x80) || v & 0xFE00_0000 != 0 {
                return None;
            }
            v = (v << 7) | u32::from(b & 0x7F);
            if b & 0x80 == 0 {
                return Some(v as usize);
            }
        }
        None
    }
    /// 255UInt16
    fn short255(&mut self) -> Option<u16> {
        Some(match self.u8()? {
            253 => self.u16()?,
            255 => u16::from(self.u8()?) + 253,
            254 => u16::from(self.u8()?) + 506,
            c => u16::from(c),
        })
    }
}

type Table = ([u8; 4], Vec<u8>);

/// Datei aus den Tabellen (Verzeichnis nach Namen sortiert, jede Tabelle auf 4 Byte aufgefüllt)
fn sfnt(flavor: u32, mut t: Vec<Table>) -> Option<Vec<u8>> {
    t.sort_by_key(|x| x.0);
    let n = u16::try_from(t.len()).ok().filter(|n| *n > 0)?;
    let log = 15 - n.leading_zeros() as u16;
    let range = 16u16 << log;
    let mut out = flavor.to_be_bytes().to_vec();
    for v in [n, range, log, n.checked_mul(16)?.checked_sub(range)?] {
        out.extend(v.to_be_bytes());
    }
    let mut at = 12 + 16 * t.len();
    for (tag, d) in &t {
        let sum = d.chunks(4).fold(0u32, |s, c| s.wrapping_add(u32::from_be_bytes([c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0), *c.get(3).unwrap_or(&0)])));
        out.extend(tag);
        out.extend(sum.to_be_bytes());
        out.extend(u32::try_from(at).ok()?.to_be_bytes());
        out.extend(u32::try_from(d.len()).ok()?.to_be_bytes());
        at += d.len().next_multiple_of(4);
    }
    for (_, d) in &t {
        out.extend(d);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    Some(out)
}

fn woff1(data: &[u8]) -> Option<Vec<u8>> {
    let mut r = Rd::new(data);
    r.take(4)?;
    let flavor = r.u32()?;
    r.take(4)?;
    let n = r.u16()?;
    r.take(2 + 4 + 4 + 20)?;
    let (mut t, mut total) = (vec![], 0usize);
    for _ in 0..n {
        let tag: [u8; 4] = r.take(4)?.try_into().ok()?;
        let (off, comp, orig) = (r.len()?, r.len()?, r.len()?);
        r.take(4)?;
        let d = data.get(off..off.checked_add(comp)?)?;
        total = total.checked_add(orig).filter(|v| *v <= MAX)?;
        let d = if comp < orig {
            let mut o = Vec::new();
            flate2::read::ZlibDecoder::new(d).take(orig as u64 + 1).read_to_end(&mut o).ok()?;
            o
        } else {
            d.to_vec()
        };
        if d.len() != orig {
            return None;
        }
        t.push((tag, d));
    }
    sfnt(flavor, t)
}

/// bekannte Tabellen-Namen in der Reihenfolge des Standards
const TAGS: [&[u8; 4]; 63] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm", b"glyf", b"loca", b"prep", b"CFF ", b"VORG", b"EBDT",
    b"EBLC", b"gasp", b"hdmx", b"kern", b"LTSH", b"PCLT", b"VDMX", b"vhea", b"vmtx", b"BASE", b"GDEF", b"GPOS", b"GSUB", b"EBSC", b"JSTF", b"MATH",
    b"CBDT", b"CBLC", b"COLR", b"CPAL", b"SVG ", b"sbix", b"acnt", b"avar", b"bdat", b"bloc", b"bsln", b"cvar", b"fdsc", b"feat", b"fmtx", b"fvar",
    b"gvar", b"hsty", b"just", b"lcar", b"mort", b"morx", b"opbd", b"prop", b"trak", b"Zapf", b"Silf", b"Glat", b"Gloc", b"Feat", b"Sill",
];

fn woff2(data: &[u8]) -> Option<Vec<u8>> {
    let mut r = Rd::new(data);
    r.take(4)?;
    let flavor = r.u32()?;
    if flavor == u32::from_be_bytes(*b"ttcf") {
        return None;
    }
    r.take(4)?;
    let n = r.u16()?;
    r.take(2 + 4)?;
    let packed = r.len()?;
    r.take(4 + 20)?;
    // Verzeichnis: Name, umgebaut?, Länge im Strom
    let (mut dir, mut total) = (vec![], 0usize);
    for _ in 0..n {
        let f = r.u8()?;
        let tag: [u8; 4] = match f & 63 {
            63 => r.take(4)?.try_into().ok()?,
            i => *TAGS[i as usize],
        };
        let orig = r.base128()?;
        let glyf = matches!(&tag, b"glyf" | b"loca");
        let changed = if glyf { f >> 6 == 0 } else { f >> 6 != 0 };
        if changed && !glyf && !(&tag == b"hmtx" && f >> 6 == 1) {
            return None;
        }
        let len = if changed { r.base128()? } else { orig };
        total = total.checked_add(len).filter(|v| *v <= MAX)?;
        dir.push((tag, changed, len));
    }
    let mut all = Vec::new();
    brotli_decompressor::Decompressor::new(r.take(packed)?, 4096).take(total as u64 + 1).read_to_end(&mut all).ok()?;
    let mut s = Rd::new(&all);
    let mut t: Vec<Table> = vec![];
    let (mut x_min, mut hmtx) = (None, None);
    for (tag, changed, len) in dir {
        let d = s.take(len)?;
        match (&tag, changed) {
            (b"glyf", true) => {
                let g = glyf(d)?;
                t.push((tag, g.glyf));
                t.push((*b"loca", g.loca));
                x_min = Some(g.x_min);
            }
            // kommt aus glyf
            (b"loca", true) => {}
            (b"hmtx", true) => hmtx = Some(d),
            _ => t.push((tag, d.to_vec())),
        }
    }
    if x_min.is_some() {
        // loca steht hier immer mit 4 Byte je Eintrag
        let head = t.iter_mut().find(|x| &x.0 == b"head")?;
        head.1.get_mut(50..52)?.copy_from_slice(&[0, 1]);
    }
    if let Some(h) = hmtx {
        let many = t.iter().find(|x| &x.0 == b"hhea")?.1.get(34..36).map(|b| u16::from_be_bytes([b[0], b[1]]))?;
        t.push((*b"hmtx", widths(h, many as usize, &x_min?)?));
    }
    sfnt(flavor, t)
}

struct Glyf {
    glyf: Vec<u8>,
    loca: Vec<u8>,
    x_min: Vec<i16>,
}

/// umgebaute Tabelle glyf → glyf + loca
fn glyf(d: &[u8]) -> Option<Glyf> {
    let mut r = Rd::new(d);
    r.take(2)?;
    let opt = r.u16()?;
    let n = r.u16()? as usize;
    r.take(2)?;
    let mut size = [0usize; 7];
    for s in &mut size {
        *s = r.len()?;
    }
    let mut part = |i: usize| r.take(size[i]).map(Rd::new);
    let (mut contours, mut points, mut flags, mut glyphs, mut comp, mut boxes, mut instr) = (part(0)?, part(1)?, part(2)?, part(3)?, part(4)?, part(5)?, part(6)?);
    let has_box = boxes.take(4 * n.div_ceil(32))?;
    let overlap = if opt & 1 != 0 { Some(r.take(n.div_ceil(8))?) } else { None };
    let bit = |m: &[u8], i: usize| m[i / 8] & (0x80 >> (i % 8)) != 0;
    let mut out = Glyf { glyf: vec![], loca: vec![], x_min: Vec::with_capacity(n) };
    for i in 0..n {
        out.loca.extend(u32::try_from(out.glyf.len()).ok()?.to_be_bytes());
        let nc = contours.u16()? as i16;
        let given = if bit(has_box, i) { Some(boxes.take(8)?) } else { None };
        let start = out.glyf.len();
        match nc {
            0 if given.is_some() => return None,
            0 => {}
            -1 => {
                out.glyf.extend(nc.to_be_bytes());
                out.glyf.extend(given?);
                let mut with_instr = false;
                loop {
                    let f = comp.u16()?;
                    let mut len = 2 + if f & 1 != 0 { 4 } else { 2 };
                    len += if f & 0x08 != 0 {
                        2
                    } else if f & 0x40 != 0 {
                        4
                    } else if f & 0x80 != 0 {
                        8
                    } else {
                        0
                    };
                    out.glyf.extend(f.to_be_bytes());
                    out.glyf.extend(comp.take(len)?);
                    with_instr |= f & 0x100 != 0;
                    if f & 0x20 == 0 {
                        break;
                    }
                }
                if with_instr {
                    let k = glyphs.short255()?;
                    out.glyf.extend(k.to_be_bytes());
                    out.glyf.extend(instr.take(k as usize)?);
                }
            }
            c if c > 0 => {
                let (mut ends, mut sum) = (Vec::with_capacity(c as usize), 0usize);
                for _ in 0..c {
                    sum += points.short255()? as usize;
                    ends.push(u16::try_from(sum.checked_sub(1)?).ok()?);
                }
                let over = overlap.is_some_and(|m| bit(m, i));
                let (mut x, mut y, mut b) = (0i32, 0i32, [i32::MAX, i32::MAX, i32::MIN, i32::MIN]);
                let (mut fs, mut xs, mut ys) = (Vec::with_capacity(sum), vec![], vec![]);
                for k in 0..sum {
                    let f = flags.u8()?;
                    let (dx, dy) = triplet(f & 0x7F, &mut glyphs)?;
                    (x, y) = (x + dx, y + dy);
                    b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                    let mut o = u8::from(f & 0x80 == 0);
                    if over && k == 0 {
                        o |= 0x40;
                    }
                    o |= delta(dx, 0x02, 0x10, &mut xs)?;
                    o |= delta(dy, 0x04, 0x20, &mut ys)?;
                    fs.push(o);
                }
                let k = glyphs.short255()?;
                out.glyf.extend(nc.to_be_bytes());
                match given {
                    Some(g) => out.glyf.extend(g),
                    None => {
                        for v in b {
                            out.glyf.extend(i16::try_from(v).ok()?.to_be_bytes());
                        }
                    }
                }
                for e in ends {
                    out.glyf.extend(e.to_be_bytes());
                }
                out.glyf.extend(k.to_be_bytes());
                out.glyf.extend(instr.take(k as usize)?);
                for v in [fs, xs, ys] {
                    out.glyf.extend(v);
                }
            }
            _ => return None,
        }
        out.x_min.push(out.glyf.get(start + 2..start + 4).map_or(0, |b| i16::from_be_bytes([b[0], b[1]])));
        out.glyf.resize(out.glyf.len().next_multiple_of(4), 0);
        if out.glyf.len() > MAX {
            return None;
        }
    }
    out.loca.extend(u32::try_from(out.glyf.len()).ok()?.to_be_bytes());
    Some(out)
}

/// Abstand eines Punkts wie in einer TrueType-Datei: 0 = gleiche Stelle, 1 Byte mit Vorzeichen im Kennbyte, sonst 2 Byte
fn delta(v: i32, short: u8, same: u8, out: &mut Vec<u8>) -> Option<u8> {
    Some(if v == 0 {
        same
    } else if let Ok(b) = u8::try_from(v.abs()) {
        out.push(b);
        if v > 0 {
            short | same
        } else {
            short
        }
    } else {
        out.extend(i16::try_from(v).ok()?.to_be_bytes());
        0
    })
}

/// Punkt-Abstand aus dem Kennbyte und 1–4 Byte (Tabelle „Triplet Encoding“)
fn triplet(f: u8, g: &mut Rd) -> Option<(i32, i32)> {
    let f = i32::from(f);
    let sign = |f: i32, m: i32| if f & 1 != 0 { m } else { -m };
    let mut b = || g.u8().map(i32::from);
    Some(if f < 10 {
        (0, sign(f, ((f & 14) << 7) + b()?))
    } else if f < 20 {
        (sign(f, (((f - 10) & 14) << 7) + b()?), 0)
    } else if f < 84 {
        let (b0, b1) = (f - 20, b()?);
        (sign(f, 1 + (b0 & 0x30) + (b1 >> 4)), sign(f >> 1, 1 + ((b0 & 0x0C) << 2) + (b1 & 0x0F)))
    } else if f < 120 {
        let (b0, b1, b2) = (f - 84, b()?, b()?);
        (sign(f, 1 + ((b0 / 12) << 8) + b1), sign(f >> 1, 1 + (((b0 % 12) >> 2) << 8) + b2))
    } else if f < 124 {
        let (b1, b2, b3) = (b()?, b()?, b()?);
        (sign(f, (b1 << 4) + (b2 >> 4)), sign(f >> 1, ((b2 & 0x0F) << 8) + b3))
    } else {
        let (b1, b2, b3, b4) = (b()?, b()?, b()?, b()?);
        (sign(f, (b1 << 8) + b2), sign(f >> 1, (b3 << 8) + b4))
    })
}

/// umgebaute Tabelle hmtx: fehlende linke Abstände sind der linke Rand der Glyphe
fn widths(d: &[u8], many: usize, x_min: &[i16]) -> Option<Vec<u8>> {
    let mut r = Rd::new(d);
    let f = r.u8()?;
    if f & 3 == 0 || f & !3 != 0 || many == 0 || many > x_min.len() {
        return None;
    }
    let adv = r.take(2 * many)?;
    let lsb = if f & 1 == 0 { Some(r.take(2 * many)?) } else { None };
    let rest = if f & 2 == 0 { Some(r.take(2 * (x_min.len() - many))?) } else { None };
    let mut out = Vec::with_capacity(4 * many);
    let at = |s: Option<&[u8]>, i: usize, x: i16| s.map_or(x.to_be_bytes(), |s| [s[2 * i], s[2 * i + 1]]);
    for (i, x) in x_min.iter().enumerate() {
        if i < many {
            out.extend(&adv[2 * i..2 * i + 2]);
            out.extend(at(lsb, i, *x));
        } else {
            out.extend(at(rest, i - many, *x));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Umriss als Text, zum Vergleichen
    #[derive(Default)]
    struct Pen(String);
    impl ttf_parser::OutlineBuilder for Pen {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0 += &format!("M{x} {y}");
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.0 += &format!("L{x} {y}");
        }
        fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
            self.0 += &format!("Q{a} {b} {x} {y}");
        }
        fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
            self.0 += &format!("C{a} {b} {c} {d} {x} {y}");
        }
        fn close(&mut self) {
            self.0 += "Z";
        }
    }
    fn outlines(d: &[u8]) -> Vec<(String, u16)> {
        let f = ttf_parser::Face::parse(d, 0).unwrap();
        (0..f.number_of_glyphs())
            .map(|g| {
                let (mut p, g) = (Pen::default(), ttf_parser::GlyphId(g));
                f.outline_glyph(g, &mut p);
                (p.0, f.glyph_hor_advance(g).unwrap_or(0))
            })
            .collect()
    }
    fn font(p: &str) -> Vec<u8> {
        std::fs::read(crate::fontlib::root().unwrap().join(p)).unwrap()
    }
    /// Tabellen einer normalen Schrift
    fn tables(d: &[u8]) -> Vec<Table> {
        let mut r = Rd::new(d);
        r.take(4).unwrap();
        let n = r.u16().unwrap();
        r.take(6).unwrap();
        (0..n)
            .map(|_| {
                let tag = r.take(4).unwrap().try_into().unwrap();
                r.take(4).unwrap();
                let (o, l) = (r.len().unwrap(), r.len().unwrap());
                (tag, d[o..o + l].to_vec())
            })
            .collect()
    }
    fn pack1(d: &[u8]) -> Vec<u8> {
        let t = tables(d);
        let mut out = b"wOFF".to_vec();
        out.extend(&d[..4]);
        out.extend([0; 4]);
        out.extend((t.len() as u16).to_be_bytes());
        out.extend([0; 30]);
        let (mut dir, mut body) = (vec![], vec![]);
        for (tag, d) in &t {
            let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::best());
            z.write_all(d).unwrap();
            let z = z.finish().unwrap();
            let z = if z.len() < d.len() { z } else { d.clone() };
            dir.extend(tag);
            for v in [44 + 20 * t.len() + body.len(), z.len(), d.len(), 0] {
                dir.extend((v as u32).to_be_bytes());
            }
            body.extend(z);
        }
        out.extend(dir);
        out.extend(body);
        out
    }

    #[test]
    fn woff_gives_back_the_same_letters() {
        let d = font("lobster/Lobster-Regular.ttf");
        let w = pack1(&d);
        assert_eq!(outlines(&unpack(&w).unwrap()), outlines(&d));
        // abgeschnitten oder verändert: nie ein Absturz
        for n in (0..w.len()).step_by(997) {
            let _ = unpack(&w[..n]);
        }
    }

    #[test]
    fn woff2_gives_back_readable_letters() {
        let w = font("reliefsingleline/ReliefSingleLineOutline-Regular.woff2");
        let u = unpack(&w).unwrap();
        let o = outlines(&u);
        assert!(o.iter().filter(|g| g.0.len() > 10).count() > 50, "{}", o.len());
        crate::textshape::check_font(&u).unwrap();
        for n in (0..w.len()).step_by(101) {
            let _ = unpack(&w[..n]);
            let mut b = w.clone();
            b[n] ^= 0x55;
            let _ = unpack(&b);
        }
    }

    /// umgebaute Tabelle von Hand: ein Dreieck mit allen Längen der Punkt-Abstände
    #[test]
    fn changed_glyph_table_is_rebuilt() {
        let mut d = vec![0, 0, 0, 0, 0, 2, 0, 1];
        // Ströme: Konturen, Punkte, Kennbytes, Glyphen, zusammengesetzt, Rahmen, Befehle
        let streams: [&[u8]; 7] = [&[0, 0, 0, 1], &[4], &[1, 11, 20 | 0x80, 127], &[100, 50, 0x23, 1, 0, 2, 0, 0], &[], &[0, 0, 0, 0], &[]];
        for s in streams {
            d.extend((s.len() as u32).to_be_bytes());
        }
        for s in streams {
            d.extend(s);
        }
        let g = glyf(&d).unwrap();
        assert_eq!(g.loca[..8], [0; 8]);
        // Punkte: (0,100) (50,100) (50-3, 100-4) mit 0x23 → dx −3, dy −4; (47+256, 96+512)
        assert_eq!(&g.glyf[..10], &[0, 1, 0, 0, 0, 96, 1, 47, 2, 96]);
        assert_eq!(g.x_min, [0, 0]);
        assert_eq!(widths(&[3, 1, 0, 2, 0], 2, &[5, -1]).unwrap(), [1, 0, 0, 5, 2, 0, 255, 255]);
        assert!(widths(&[3, 1, 0], 2, &[5, -1]).is_none());
    }

    #[test]
    fn other_files_stay_as_they_are() {
        assert_eq!(unpack(b"OTTOabc").unwrap().as_ref(), b"OTTOabc");
        assert!(unpack(b"wOF2").is_none() && unpack(b"wOFF").is_none() && unpack(b"a").is_none());
    }
}
