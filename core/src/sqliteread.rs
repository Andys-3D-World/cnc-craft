//! SQLITE-DATEIEN NUR LESEN – gerade so viel vom offenen, beschriebenen Dateiformat (sqlite.org/fileformat2.html), wie für
//! fremde Werkzeuglisten nötig ist (vectrictools.rs). Keine Bibliothek: CNC Craft schreibt nie in solche Dateien, und eine
//! ganze Datenbank einzubauen wäre dafür zu viel.
//!
//! Jede Zahl der Datei wird geprüft, bevor sie benutzt wird: kaputte oder böse Dateien geben einen Fehler, keinen Absturz.
//! Änderungen, die ein anderes Programm noch in der Nebendatei `-wal` liegen hat, sind nicht dabei.
use std::collections::{HashMap, HashSet};

const MAGIC: &[u8] = b"SQLite format 3\0";
/// höchstens so viele Zeilen je Tabelle
const MAX_ROWS: usize = 200_000;
/// höchstens so lang ist ein Feld (Umrisse von Formfräsern sind einige kB)
const MAX_FIELD: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}
impl Cell {
    pub fn num(&self) -> Option<f64> {
        match self {
            Cell::Int(i) => Some(*i as f64),
            Cell::Real(r) => Some(*r).filter(|r| r.is_finite()),
            // Kennungen und Zahlen dürfen in SQLite auch als Text in der Spalte stehen
            Cell::Text(t) => t.trim().parse().ok().filter(|r: &f64| r.is_finite()),
            _ => None,
        }
    }
    /// Text oder Zahl als Text; leer = nichts
    pub fn text(&self) -> Option<String> {
        match self {
            Cell::Text(t) => Some(t.clone()),
            Cell::Int(i) => Some(i.to_string()),
            Cell::Real(r) => Some(crate::jsmath::js_num(*r)),
            _ => None,
        }
        .filter(|t| !t.is_empty())
    }
}

pub type Row = HashMap<String, Cell>;

pub fn is_sqlite(b: &[u8]) -> bool {
    b.starts_with(MAGIC)
}

pub struct Db<'a> {
    b: &'a [u8],
    page: usize,
    usable: usize,
    /// 1 = UTF-8, 2 = UTF-16 LE, 3 = UTF-16 BE
    enc: u32,
    /// Tabelle (klein geschrieben) → (erste Seite, Spalten, Spalte mit der Zeilennummer)
    tables: HashMap<String, (usize, Vec<String>, Option<usize>)>,
}

fn be(b: &[u8], at: usize, n: usize) -> Option<u64> {
    Some(b.get(at..at.checked_add(n)?)?.iter().fold(0, |a, x| a << 8 | *x as u64))
}
/// Zahl mit wechselnder Länge: (Wert, Länge)
fn varint(b: &[u8], at: usize) -> Option<(u64, usize)> {
    let mut v = 0u64;
    for i in 0..9 {
        let c = *b.get(at.checked_add(i)?)?;
        if i == 8 {
            return Some((v << 8 | c as u64, 9));
        }
        v = v << 7 | (c & 0x7f) as u64;
        if c & 0x80 == 0 {
            return Some((v, i + 1));
        }
    }
    None
}

impl<'a> Db<'a> {
    pub fn open(b: &'a [u8]) -> Option<Db<'a>> {
        if !is_sqlite(b) || b.len() < 512 {
            return None;
        }
        let page = match be(b, 16, 2)? as usize {
            1 => 65536,
            p => p,
        };
        if !(512..=65536).contains(&page) || !page.is_power_of_two() {
            return None;
        }
        let usable = page - *b.get(20)? as usize;
        if usable < 480 {
            return None;
        }
        let enc = be(b, 56, 4)? as u32;
        let mut db = Db { b, page, usable, enc: if enc == 0 { 1 } else { enc }, tables: HashMap::new() };
        let names = ["type", "name", "tbl_name", "rootpage", "sql"].map(String::from).to_vec();
        for r in db.read(1, &names, None)? {
            if r.get("type").and_then(Cell::text).as_deref() != Some("table") {
                continue;
            }
            let (Some(name), Some(root), Some(sql)) = (r.get("name").and_then(Cell::text), r.get("rootpage").and_then(Cell::num), r.get("sql").and_then(Cell::text)) else { continue };
            // ohne Zeilennummern liegt die Tabelle anders in der Datei: nicht unterstützt
            if sql.to_uppercase().contains("WITHOUT ROWID") {
                continue;
            }
            let (cols, key) = columns(&sql);
            db.tables.insert(name.to_lowercase(), (root as usize, cols, key));
        }
        Some(db)
    }
    /// Alle Zeilen einer Tabelle; fehlt sie oder ist sie kaputt: None
    pub fn rows(&self, table: &str) -> Option<Vec<Row>> {
        let (root, cols, key) = self.tables.get(table)?;
        self.read(*root, cols, *key)
    }

    fn read(&self, root: usize, cols: &[String], key: Option<usize>) -> Option<Vec<Row>> {
        let (mut out, mut seen, mut todo) = (vec![], HashSet::new(), vec![root]);
        while let Some(n) = todo.pop() {
            // eine Seite kommt in einem Baum nur einmal vor
            if n == 0 || !seen.insert(n) {
                return None;
            }
            let p = self.b.get((n - 1).checked_mul(self.page)?..n.checked_mul(self.page)?)?;
            let h = if n == 1 { 100 } else { 0 };
            let (kind, count) = (p[h], be(p, h + 3, 2)? as usize);
            let cell = |i: usize, head: usize| be(p, h + head + 2 * i, 2).map(|v| v as usize);
            match kind {
                0x05 => {
                    // Zwischen-Seite: die Kinder in ihrer Reihenfolge (der Stapel nimmt sie von hinten)
                    todo.push(be(p, h + 8, 4)? as usize);
                    for i in (0..count).rev() {
                        todo.push(be(p, cell(i, 12)?, 4)? as usize);
                    }
                }
                0x0d => {
                    for i in 0..count {
                        if out.len() >= MAX_ROWS {
                            return None;
                        }
                        out.push(self.row(p, cell(i, 8)?, cols, key)?);
                    }
                }
                _ => return None,
            }
        }
        Some(out)
    }

    fn row(&self, p: &[u8], at: usize, cols: &[String], key: Option<usize>) -> Option<Row> {
        let (len, a) = varint(p, at)?;
        let (id, c) = varint(p, at + a)?;
        let data = self.payload(p, at + a + c, usize::try_from(len).ok()?)?;
        let (head, mut h) = varint(&data, 0)?;
        let (head, mut at, mut i, mut row) = (usize::try_from(head).ok()?, usize::try_from(head).ok()?, 0, Row::new());
        while h < head {
            let (t, k) = varint(&data, h)?;
            h += k;
            let (v, n) = self.value(&data, at, t)?;
            at += n;
            if let Some(name) = cols.get(i) {
                let v = if key == Some(i) && v == Cell::Null { Cell::Int(id as i64) } else { v };
                row.insert(name.clone(), v);
            }
            i += 1;
        }
        Some(row)
    }

    /// Inhalt einer Zelle, auch wenn er auf eigenen Seiten weitergeht
    fn payload(&self, p: &[u8], at: usize, len: usize) -> Option<Vec<u8>> {
        if len > MAX_FIELD {
            return None;
        }
        let (u, max) = (self.usable, self.usable - 35);
        if len <= max {
            return Some(p.get(at..at + len)?.to_vec());
        }
        let min = (u - 12) * 32 / 255 - 23;
        let k = min + (len - min) % (u - 4);
        let here = if k <= max { k } else { min };
        let mut out = p.get(at..at + here)?.to_vec();
        let mut next = be(p, at + here, 4)? as usize;
        while out.len() < len {
            if next == 0 {
                return None;
            }
            let q = self.b.get((next - 1).checked_mul(self.page)?..next.checked_mul(self.page)?)?;
            let take = (len - out.len()).min(u - 4);
            out.extend(&q[4..4 + take]);
            next = be(q, 0, 4)? as usize;
        }
        Some(out)
    }

    /// Wert nach seiner Art: (Wert, Länge)
    fn value(&self, d: &[u8], at: usize, t: u64) -> Option<(Cell, usize)> {
        let int = |n: usize| -> Option<(Cell, usize)> {
            let v = be(d, at, n)?;
            let s = 64 - 8 * n as u32;
            Some((Cell::Int(((v << s) as i64) >> s), n))
        };
        Some(match t {
            0 => (Cell::Null, 0),
            1..=4 => int(t as usize)?,
            5 => int(6)?,
            6 => int(8)?,
            7 => (Cell::Real(f64::from_bits(be(d, at, 8)?)), 8),
            8 | 9 => (Cell::Int(t as i64 - 8), 0),
            10 | 11 => return None,
            _ => {
                let n = usize::try_from((t - 12) / 2).ok()?;
                let b = d.get(at..at.checked_add(n)?)?;
                (if t % 2 == 0 { Cell::Blob(b.to_vec()) } else { Cell::Text(self.string(b)) }, n)
            }
        })
    }
    fn string(&self, b: &[u8]) -> String {
        let wide = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>());
        match self.enc {
            2 => wide(u16::from_le_bytes),
            3 => wide(u16::from_be_bytes),
            _ => String::from_utf8_lossy(b).into_owned(),
        }
    }
}

/// Spalten aus `CREATE TABLE … ( … )`, klein geschrieben, und die Spalte, deren Wert die Zeilennummer ist (INTEGER PRIMARY KEY)
fn columns(sql: &str) -> (Vec<String>, Option<usize>) {
    let (mut parts, mut now, mut depth, mut quote) = (vec![], String::new(), 0, None);
    let mut it = sql.chars().peekable();
    while let Some(c) = it.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            if depth > 0 {
                now.push(c);
            }
            continue;
        }
        match c {
            // Bemerkungen im Bauplan der Tabelle
            '-' if it.peek() == Some(&'-') => while it.next_if(|c| *c != '\n').is_some() {},
            '"' | '`' | '\'' | '[' => {
                quote = Some(if c == '[' { ']' } else { c });
                if depth > 0 {
                    now.push(c);
                }
            }
            '(' => {
                depth += 1;
                if depth > 1 {
                    now.push(c);
                }
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                now.push(c);
            }
            ',' if depth == 1 => parts.push(std::mem::take(&mut now)),
            _ if depth > 0 => now.push(c),
            _ => {}
        }
    }
    parts.push(now);
    let (mut names, mut key) = (vec![], None);
    for p in parts {
        let p = p.trim();
        let (name, rest) = match p.chars().next() {
            Some(q @ ('"' | '`' | '\'' | '[')) => p[1..].split_once(if q == '[' { ']' } else { q }).unwrap_or((&p[1..], "")),
            Some(_) => p.split_once(char::is_whitespace).unwrap_or((p, "")),
            None => continue,
        };
        let plain = !p.starts_with(['"', '`', '\'', '[']);
        // Regeln für die ganze Tabelle sind keine Spalten
        if plain && ["PRIMARY", "UNIQUE", "CHECK", "FOREIGN", "CONSTRAINT"].contains(&name.split('(').next().unwrap_or("").to_uppercase().as_str()) {
            continue;
        }
        let rest = rest.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
        if rest.starts_with("INTEGER PRIMARY KEY") && !rest.contains("DESC") {
            key = Some(names.len());
        }
        names.push(name.to_lowercase());
    }
    (names, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_of_a_table() {
        let (c, k) = columns("CREATE TABLE \"my, table\" (id INTEGER PRIMARY KEY, \"Tool Name\" TEXT NOT NULL DEFAULT ('a,b'), -- note, with comma\n [size] REAL CHECK (size > 0), num DECIMAL(10,2), PRIMARY KEY(id, size), UNIQUE(num))");
        assert_eq!((c, k), (["id", "tool name", "size", "num"].map(String::from).to_vec(), Some(0)));
        assert_eq!(columns("CREATE TABLE t(id TEXT PRIMARY KEY, n INT)"), (["id", "n"].map(String::from).to_vec(), None));
        assert_eq!(columns("nonsense").1, None);
    }

    #[test]
    fn numbers_of_changing_length() {
        assert_eq!(varint(&[0x05], 0), Some((5, 1)));
        assert_eq!(varint(&[0x81, 0x00], 0), Some((128, 2)));
        assert_eq!(varint(&[0xff; 9], 0), Some((u64::MAX, 9)));
        assert_eq!(varint(&[0x81], 0), None);
    }
}
