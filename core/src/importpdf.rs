//! PDF/AI-IMPORT – Zwilling von `pdfParse` in `src/importers/pdfParse.ts`.
//!
//! Sucht die Seiteninhalte (Streams, auch FlateDecode/ASCII85/ASCIIHex) und führt deren Zeichenbefehle aus: Linien,
//! Bézierkurven, Rechtecke, Transformationen (cm, q/Q). Text und Bilder werden übersprungen.
//! Folgt dem TypeScript Zeile für Zeile auf den Bytes (der Text im Fenster ist windows-1252: ein Zeichen je Byte;
//! nur 0xA0 zählt dort zusätzlich als Leerraum). Kurven: der Test vergleicht Zahlen auf 1e-9 genau.
//! Entpacken: wie DecompressionStream in Node ein Fehler bei abgeschnittenen Daten, falscher Prüfsumme und Resten danach.
//! Dazugekommen ist hier: mehrere Streams einer Seite sind ein Inhalt (/Contents [1 0 R 2 0 R]), Gruppen (Form XObjects, `Do`),
//! gedrehte Seiten (/Rotate) und eigene Einheiten (/UserUnit). Seiten und Verweise stehen auch in Objekt-Streams.
//! Eingelesen wird, was die Seite zeigt: Schnittmasken (W, /BBox, importclip.rs) schneiden ab, ausgeblendete Ebenen (/OC)
//! bleiben weg, Farbverläufe (sh) geben den Rand ihrer Maske. Gepackt auch mit LZW und RunLength (alte Dateien).
//! Gemeinsame Fälle: `tests/fixtures/importpdf-cases.json` (festgehalten von `tests/importPdfRust.test.ts`).

use crate::gcodesim::hypot2;
use crate::importclip::{Clip, Paint};
use crate::importdxf::parse_float;
use crate::importplt::{Pt, CURVE_TOL};
use crate::importsvg::flatten_cubic;
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

const PT_TO_MM: f64 = 25.4 / 72.0;
const INFLATE_MAX: usize = 64 * 1024 * 1024;
/// Gruppen rufen Gruppen auf und vervielfachen sich dabei: so tief, so viele Bytes und so viele Punkte höchstens
const FORM_DEPTH: usize = 24;
const FORM_WORK: usize = 100_000_000;
const FORM_POINTS: usize = 5_000_000;
type Mat = [f64; 6];

#[derive(Serialize, Clone, Debug)]
pub struct Path {
    pub pts: Vec<Pt>,
    pub closed: bool,
}
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Parsed {
    pub kind: &'static str,
    pub paths: Vec<Path>,
    pub contents: usize,
    pub text_blocks: usize,
    pub skipped_filters: usize,
    /// Gruppen, die nicht zu finden oder nicht zu lesen waren: Teile der Zeichnung fehlen
    #[serde(skip_serializing_if = "none")]
    pub missing: usize,
    /// Zeichnungen, die auf keiner Seite liegen (ausgeblendete Ebenen von Illustrator, alte Stände): weggelassen
    #[serde(skip_serializing_if = "none")]
    pub off_page: usize,
    /// Pfade, die eine Schnittmaske ganz oder zum Teil verdeckt
    #[serde(skip_serializing_if = "none")]
    pub clipped: usize,
    /// Pfade auf ausgeblendeten Ebenen: weggelassen
    #[serde(skip_serializing_if = "none")]
    pub hidden: usize,
}
fn none(n: &usize) -> bool {
    *n == 0
}

/// `\s` im Fenster für ein Byte (windows-1252)
fn ws(b: u8) -> bool {
    matches!(b, 9..=13 | 32 | 0xA0)
}
fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}
fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    (from..=h.len().checked_sub(n.len())?).find(|&i| h[i..].starts_with(n))
}
fn mat_mul(m: &Mat, n: &Mat) -> Mat {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}
fn mat_apply(m: &Mat, x: f64, y: f64) -> Pt {
    Pt { x: m[0] * x + m[2] * y + m[4], y: m[1] * x + m[3] * y + m[5] }
}

/// Muster, die einen Stream ausschließen (Bilder, Schriften, Objekt-Streams …) – die Regel aus pdfParse.ts
fn skip_dict(d: &[u8]) -> bool {
    let at = |i: usize, s: &[u8]| d[i..].starts_with(s);
    let spaces = |mut j: usize| {
        while j < d.len() && ws(d[j]) {
            j += 1;
        }
        j
    };
    (0..d.len()).any(|i| {
        if at(i, b"/Subtype") {
            let j = spaces(i + 8);
            if d.get(j) == Some(&b'/') {
                return true;
            }
        }
        if at(i, b"/Length") && matches!(d.get(i + 7), Some(b'1'..=b'3')) && !d.get(i + 8).is_some_and(|&b| word(b)) {
            return true;
        }
        if at(i, b"/Type") {
            let j = spaces(i + 5);
            if d.get(j) == Some(&b'/') && [&b"XRef"[..], b"ObjStm", b"Metadata", b"XObject", b"EmbeddedFile"].iter().any(|n| d[j + 1..].starts_with(n)) {
                return true;
            }
        }
        if at(i, b"/FunctionType") || at(i, b"/ShadingType") || at(i, b"/PatternType") {
            return true;
        }
        if at(i, b"/N") {
            let j = spaces(i + 2);
            if j > i + 2 && matches!(d.get(j), Some(b'1' | b'3' | b'4')) && !d.get(j + 1).is_some_and(|&b| word(b)) {
                return true;
            }
        }
        false
    })
}

/// Filter-Namen: erstes `/Filter\s*(\[[^\]]*\]|\/\w+)`, darin alle `/\w+`
fn filters(d: &[u8]) -> Vec<String> {
    for i in 0..d.len() {
        if !d[i..].starts_with(b"/Filter") {
            continue;
        }
        let mut j = i + 7;
        while j < d.len() && ws(d[j]) {
            j += 1;
        }
        let group: Option<&[u8]> = match d.get(j) {
            Some(b'[') => d[j + 1..].iter().position(|&b| b == b']').map(|k| &d[j..j + 2 + k]),
            Some(b'/') if d.get(j + 1).is_some_and(|&b| word(b)) => {
                let mut k = j + 1;
                while k < d.len() && word(d[k]) {
                    k += 1;
                }
                Some(&d[j..k])
            }
            _ => None,
        };
        let Some(g) = group else { continue };
        let mut out = Vec::new();
        let mut k = 0;
        while k < g.len() {
            if g[k] == b'/' && g.get(k + 1).is_some_and(|&b| word(b)) {
                let mut e = k + 1;
                while e < g.len() && word(g[e]) {
                    e += 1;
                }
                out.push(String::from_utf8_lossy(&g[k..e]).into_owned());
                k = e;
            } else {
                k += 1;
            }
        }
        return out;
    }
    vec![]
}

fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    use flate2::{Decompress, FlushDecompress, Status};
    let mut z = Decompress::new(true);
    let mut out: Vec<u8> = Vec::with_capacity(data.len() * 4 + 64);
    loop {
        if out.len() == out.capacity() {
            if out.len() > INFLATE_MAX {
                return None; // Obergrenze wie inflateLimited
            }
            out.reserve(out.len().max(64 * 1024));
        }
        let before = (z.total_in(), z.total_out());
        let st = z.decompress_vec(&data[z.total_in() as usize..], &mut out, FlushDecompress::None).ok()?;
        if st == Status::StreamEnd {
            // Reste nach dem Ende: DecompressionStream meldet „Trailing junk“. Zeilenenden vor `endstream` sind keine Reste –
            // erst hier, denn auch die Prüfsumme am Schluss kann auf 0x0A oder 0x0D enden
            let clean = data[z.total_in() as usize..].iter().all(|b| matches!(b, 10 | 13));
            return (clean && out.len() <= INFLATE_MAX).then_some(out);
        }
        if (z.total_in(), z.total_out()) == before && out.len() < out.capacity() {
            return None; // abgeschnitten
        }
    }
}

fn ascii85(src: &[u8]) -> Vec<u8> {
    let s = src.strip_prefix(b"<~").unwrap_or(src);
    let mut out = Vec::new();
    let mut group: Vec<f64> = Vec::new();
    let word4 = |v: f64| {
        let u = v.rem_euclid(4294967296.0) as u64 as u32;
        u.to_be_bytes()
    };
    for &c in s {
        if c == b'~' {
            break;
        }
        if c == b'z' && group.is_empty() {
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        if !(33..=117).contains(&c) {
            continue;
        }
        group.push(f64::from(c - 33));
        if group.len() == 5 {
            out.extend_from_slice(&word4(group.iter().fold(0.0, |v, g| v * 85.0 + g)));
            group.clear();
        }
    }
    if !group.is_empty() {
        let n = group.len();
        group.resize(5, 84.0);
        out.extend_from_slice(&word4(group.iter().fold(0.0, |v, g| v * 85.0 + g))[..n - 1]);
    }
    out
}

fn ascii_hex(src: &[u8]) -> Vec<u8> {
    let s: Vec<u8> = src.iter().copied().filter(|b| b.is_ascii_hexdigit()).collect();
    let hex = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
    s.chunks(2).map(|p| hex(p[0]) * 16 + p.get(1).map_or(0, |&b| hex(b))).collect()
}

/// LZW: Codes mit 9 bis 12 Bit, 256 = Liste leeren, 257 = Ende. `early`: ein Bit mehr schon einen Code früher (üblich)
fn lzw(src: &[u8], early: bool) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::with_capacity(src.len() * 3);
    // Code ab 258 → Stelle und Länge in `out`: jeder Eintrag ist der letzte Text und ein Zeichen mehr
    let mut list: Vec<(usize, usize)> = vec![];
    let (mut bits, mut have, mut wide) = (0u32, 0u32, 9u32);
    let mut last: Option<(usize, usize)> = None;
    for &b in src {
        bits = (bits << 8) | u32::from(b);
        have += 8;
        if have < wide {
            continue;
        }
        have -= wide;
        let code = ((bits >> have) & ((1 << wide) - 1)) as usize;
        bits &= (1 << have) - 1;
        match code {
            256 => {
                list.clear();
                (wide, last) = (9, None);
                continue;
            }
            257 => return Some(out),
            _ => {}
        }
        let at = out.len();
        if code < 256 {
            out.push(code as u8);
        } else {
            // der Eintrag, der gerade erst entsteht: letzter Text und sein erstes Zeichen
            let (from, len) = match (list.get(code - 258), last) {
                (Some(e), _) => *e,
                (None, Some((f, l))) if code - 258 == list.len() => (f, l + 1),
                _ => return None,
            };
            for k in from..from + len {
                out.push(out[k]);
            }
        }
        if out.len() > INFLATE_MAX {
            return None;
        }
        if let (Some((f, l)), true) = (last, list.len() < 4096 - 258) {
            list.push((f, l + 1));
        }
        last = Some((at, out.len() - at));
        // die Liste hinkt beim Auspacken einen Eintrag hinterher
        let next = 258 + list.len() + usize::from(early);
        wide = if next >= 2048 { 12 } else if next >= 1024 { 11 } else if next >= 512 { 10 } else { 9 };
    }
    // ohne Ende-Zeichen: was da ist
    (!out.is_empty()).then_some(out)
}
fn run_length(src: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (vec![], 0);
    while i < src.len() && src[i] != 128 && out.len() <= INFLATE_MAX {
        let n = usize::from(src[i]);
        if n < 128 {
            out.extend_from_slice(&src[(i + 1).min(src.len())..(i + 2 + n).min(src.len())]);
            i += 2 + n;
        } else {
            out.extend(std::iter::repeat_n(src.get(i + 1).copied().unwrap_or(0), 257 - n));
            i += 2;
        }
    }
    out
}

/// `/(^|\s)(re|m)\s/` und `/(^|\s)[SsfFBb]\*?(\s|$)/`: hat der Stream Zeichenbefehle?
fn looks_like_drawing(t: &[u8]) -> bool {
    let start = |i: usize| i == 0 || ws(t[i - 1]);
    let path = (0..t.len()).any(|i| start(i) && (t[i..].starts_with(b"re") && t.get(i + 2).is_some_and(|&b| ws(b)) || t[i] == b'm' && t.get(i + 1).is_some_and(|&b| ws(b))));
    let paint = (0..t.len()).any(|i| {
        if !start(i) || !b"SsfFBb".contains(&t[i]) {
            return false;
        }
        let end = |j: usize| j == t.len() || ws(t[j]);
        end(i + 1) || (t.get(i + 1) == Some(&b'*') && end(i + 2))
    });
    path && paint
}

/// Stream auspacken; None = unbekannter Filter oder kaputte Daten
fn unpack(dict: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let mut data = data.to_vec();
    for f in filters(dict) {
        data = match f.as_str() {
            "/FlateDecode" | "/Fl" => inflate(&data)?,
            "/ASCII85Decode" | "/A85" => ascii85(&data),
            "/ASCIIHexDecode" | "/AHx" => ascii_hex(&data),
            "/LZWDecode" | "/LZW" => {
                let late = find(dict, b"/EarlyChange", 0).is_some_and(|i| dict[i + 12..].iter().find(|b| !ws(**b)) == Some(&b'0'));
                lzw(&data, !late)?
            }
            "/RunLengthDecode" | "/RL" => run_length(&data),
            _ => return None,
        };
    }
    Some(data)
}

// ---- Objekte der Datei: Seiten, Verweise, Gruppen ----

/// Wert in einem PDF-Objekt; Text, true/false und Unbekanntes sind `Other`
#[derive(Clone, Debug)]
enum Val {
    Num(f64),
    Name(Vec<u8>),
    Ref(u32),
    Arr(Vec<Val>),
    Dict(Vec<(Vec<u8>, Val)>),
    Other,
}
impl Val {
    fn get(&self, k: &[u8]) -> Option<&Val> {
        match self {
            Val::Dict(d) => d.iter().find(|e| e.0 == k).map(|e| &e.1),
            _ => None,
        }
    }
    fn is(&self, k: &[u8], name: &[u8]) -> bool {
        matches!(self.get(k), Some(Val::Name(n)) if n == name)
    }
    fn nums<const N: usize>(&self) -> Option<[f64; N]> {
        let Val::Arr(a) = self else { return None };
        let v: Vec<f64> = a.iter().filter_map(|v| if let Val::Num(n) = v { Some(*n) } else { None }).collect();
        (v.len() == a.len()).then(|| v.try_into().ok()).flatten()
    }
}
/// Name ohne Schrägstrich, `#41` ausgeschrieben
fn plain_name(n: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (Vec::with_capacity(n.len()), 0);
    let hex = |k: usize| n.get(k).and_then(|&b| (b as char).to_digit(16));
    while i < n.len() {
        match (n[i], hex(i + 1), hex(i + 2)) {
            (b'#', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}
fn gap(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}
/// kleiner Leser für Werte in Objekten; Kaputtes endet mit dem, was bis dahin gelesen ist
struct Read<'a> {
    b: &'a [u8],
    i: usize,
}
impl Read<'_> {
    fn space(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            if c == b'%' {
                while self.b.get(self.i).is_some_and(|c| *c != b'\n' && *c != b'\r') {
                    self.i += 1;
                }
            } else if gap(c) {
                self.i += 1;
            } else {
                break;
            }
        }
    }
    fn word(&mut self) -> &[u8] {
        let a = self.i;
        while self.b.get(self.i).is_some_and(|c| !gap(*c) && !b"/[]()<>{}%".contains(c)) {
            self.i += 1;
        }
        &self.b[a..self.i]
    }
    fn int(&mut self) -> Option<u32> {
        self.space();
        std::str::from_utf8(self.word()).ok()?.parse().ok()
    }
    fn val(&mut self, deep: usize) -> Option<Val> {
        self.space();
        if deep > 40 {
            return None;
        }
        Some(match *self.b.get(self.i)? {
            b'/' => {
                self.i += 1;
                Val::Name(plain_name(self.word()))
            }
            b'(' => {
                self.i = skip_string(self.b, self.i);
                Val::Other
            }
            b'<' if self.b.get(self.i + 1) == Some(&b'<') => {
                self.i += 2;
                let mut d = vec![];
                loop {
                    self.space();
                    if self.b.get(self.i) != Some(&b'/') {
                        self.i += if self.b[self.i.min(self.b.len())..].starts_with(b">>") { 2 } else { 0 };
                        break;
                    }
                    self.i += 1;
                    let k = plain_name(self.word());
                    let Some(v) = self.val(deep + 1) else { break };
                    d.push((k, v));
                }
                Val::Dict(d)
            }
            b'<' => {
                self.i = find(self.b, b">", self.i).map_or(self.b.len(), |e| e + 1);
                Val::Other
            }
            b'[' => {
                self.i += 1;
                let mut a = vec![];
                loop {
                    self.space();
                    if self.b.get(self.i) == Some(&b']') {
                        self.i += 1;
                        break;
                    }
                    let Some(v) = self.val(deep + 1) else { break };
                    a.push(v);
                }
                Val::Arr(a)
            }
            _ => {
                let w = self.word().to_vec();
                if w.is_empty() {
                    return None;
                }
                if !is_number(&w) {
                    return Some(Val::Other);
                }
                let v = parse_float(std::str::from_utf8(&w).unwrap_or(""));
                // „12 0 R“ ist ein Verweis
                let at = self.i;
                if w.iter().all(u8::is_ascii_digit) && self.int().is_some() {
                    self.space();
                    if self.word() == b"R" {
                        return Some(std::str::from_utf8(&w).ok().and_then(|s| s.parse().ok()).map_or(Val::Other, Val::Ref));
                    }
                }
                self.i = at;
                Val::Num(v)
            }
        })
    }
}
/// hinter den Text in runden Klammern, der bei `i` anfängt
fn skip_string(b: &[u8], mut i: usize) -> usize {
    let mut depth = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        i += 1;
        if depth == 0 {
            break;
        }
    }
    i.min(b.len())
}

/// Ein Stream, wie er in der Datei steht: Nummer des Objekts, Angaben davor, Daten
#[derive(Clone)]
struct Raw {
    num: Option<u32>,
    dict: (usize, usize),
    data: (usize, usize),
}
/// Wo ein Objekt steht: in der Datei (`src` 0) oder im ausgepackten Objekt-Stream Nummer `src` − 1
struct Obj {
    src: usize,
    at: (usize, usize),
    stream: Option<Raw>,
}
struct File<'a> {
    b: &'a [u8],
    packed: Vec<Vec<u8>>,
    /// Nummer → Objekt; steht eine Nummer mehrmals da (nachträglich geändert), gilt die letzte
    objs: BTreeMap<u32, Obj>,
    raws: Vec<Raw>,
    /// es gibt Gruppen (Form XObjects) – sonst kann `Do` nur ein Bild meinen
    forms: bool,
    /// ausgeblendete Ebenen (Nummern ihrer Objekte)
    off: HashSet<u32>,
    read: RefCell<HashMap<u32, Option<Rc<Val>>>>,
    unpacked: Cell<usize>,
}
/// Was in /Resources einen Namen hat: Gruppen und Bilder, dazu Ebenen, die gerade ausgeblendet sind
#[derive(Default)]
struct Named {
    objects: HashMap<Vec<u8>, u32>,
    dark: HashSet<Vec<u8>>,
}
type Names = Rc<Named>;

impl<'a> File<'a> {
    fn new(b: &'a [u8]) -> File<'a> {
        let mut f = File { b, packed: vec![], objs: BTreeMap::new(), raws: vec![], forms: false, off: HashSet::new(), read: RefCell::default(), unpacked: Cell::new(0) };
        let (mut last, mut seen) = (0, 0);
        while let Some(m) = find(b, b"stream", last) {
            // stream\r?\n
            let nl = if b.get(m + 6) == Some(&b'\n') {
                1
            } else if b.get(m + 6) == Some(&b'\r') && b.get(m + 7) == Some(&b'\n') {
                2
            } else {
                last = m + 1;
                continue;
            };
            let start = m + 6 + nl;
            let Some(end) = find(b, b"endstream", start) else { break };
            f.index(seen, m);
            let dict = (0..=m).rev().find(|&q| b[q..].starts_with(b"obj")).map_or((m, m), |q| (q, m));
            let mut raw = Raw { num: None, dict, data: (start, end) };
            raw.num = number_before(b, dict.0).map(|n| n.0).filter(|_| dict.0 < m);
            let info = Read { b: &b[dict.0..m], i: 3.min(m - dict.0) }.val(0).unwrap_or(Val::Other);
            f.forms |= info.is(b"Subtype", b"Form");
            if let Some(o) = raw.num.and_then(|n| f.objs.get_mut(&n)).filter(|o| o.src == 0 && o.at.0 == dict.0 + 3) {
                o.stream = Some(raw.clone());
            }
            if info.is(b"Type", b"ObjStm") {
                f.unfold(&raw, &info);
            }
            f.raws.push(raw);
            last = end + 9;
            seen = last;
        }
        f.index(seen, b.len());
        f.off = f.layers_off();
        f
    }
    /// Ebenen, die beim Öffnen nicht zu sehen sind: /OCProperties /D mit /BaseState, /ON und /OFF
    fn layers_off(&self) -> HashSet<u32> {
        let refs = |v: Option<Rc<Val>>| match v.as_deref() {
            Some(Val::Arr(a)) => a.iter().filter_map(|v| if let Val::Ref(n) = v { Some(*n) } else { None }).collect(),
            _ => vec![],
        };
        // Catalog gibt es einen, nach Änderungen mehrere: der letzte mit Ebenen
        let find_all = || {
            let c = self.objs.values().filter(|o| o.stream.is_none()).filter_map(|o| self.parse(o)).filter(|v| v.is(b"Type", b"Catalog") && v.get(b"OCProperties").is_some()).last()?;
            self.follow(c.get(b"OCProperties")?)
        };
        let Some(all) = (find(self.b, b"/OCProperties", 0).is_some() || self.packed.iter().any(|p| find(p, b"/OCProperties", 0).is_some())).then(find_all).flatten() else { return HashSet::new() };
        let Some(d) = all.get(b"D").and_then(|d| self.follow(d)) else { return HashSet::new() };
        let list = |v: &Val, k: &[u8]| refs(v.get(k).and_then(|v| self.follow(v)));
        let mut off: HashSet<u32> = if d.is(b"BaseState", b"OFF") { list(&all, b"OCGs").into_iter().collect() } else { HashSet::new() };
        for n in list(&d, b"ON") {
            off.remove(&n);
        }
        off.extend(list(&d, b"OFF"));
        off
    }
    /// Ebene (OCG) oder Verbund von Ebenen (OCMD mit /P) – gerade ausgeblendet?
    fn dark(&self, v: &Val) -> bool {
        if self.off.is_empty() {
            return false;
        }
        if let Val::Ref(n) = v {
            if self.off.contains(n) {
                return true;
            }
        }
        let Some(m) = self.follow(v) else { return false };
        if !m.is(b"Type", b"OCMD") {
            return false;
        }
        let of: Vec<bool> = match m.get(b"OCGs") {
            Some(Val::Ref(n)) if self.obj(*n).is_none_or(|o| !matches!(*o, Val::Arr(_))) => vec![self.off.contains(n)],
            Some(l) => match self.follow(l).as_deref() {
                Some(Val::Arr(a)) => a.iter().filter_map(|v| if let Val::Ref(n) = v { Some(self.off.contains(n)) } else { None }).collect(),
                _ => vec![],
            },
            None => vec![],
        };
        let shown = match m.get(b"P") {
            Some(Val::Name(p)) if p == b"AllOn" => of.iter().all(|o| !o),
            Some(Val::Name(p)) if p == b"AnyOff" => of.iter().any(|o| *o),
            Some(Val::Name(p)) if p == b"AllOff" => of.iter().all(|o| *o),
            _ => of.iter().any(|o| !o),
        };
        !of.is_empty() && !shown
    }
    /// Objekte „12 0 obj“ zwischen zwei Streams merken
    fn index(&mut self, from: usize, to: usize) {
        let mut prev: Option<u32> = None;
        let mut i = from;
        while let Some(q) = find(&self.b[..to], b"obj", i) {
            i = q + 3;
            let Some((n, at)) = number_before(self.b, q).filter(|n| n.1 >= from) else { continue };
            if let Some(o) = prev.and_then(|p| self.objs.get_mut(&p)) {
                o.at.1 = at;
            }
            self.objs.insert(n, Obj { src: 0, at: (i, to), stream: None });
            prev = Some(n);
        }
    }
    /// Objekte aus einem Objekt-Stream (/Type /ObjStm): vorne Paare „Nummer Stelle“, ab /First die Objekte
    fn unfold(&mut self, raw: &Raw, info: &Val) {
        let (Some(Val::Num(n)), Some(Val::Num(first))) = (info.get(b"N"), info.get(b"First")) else { return };
        let Some(data) = self.unpack(raw) else { return };
        let (n, first) = ((*n as usize).min(data.len()), *first as usize);
        let mut r = Read { b: &data, i: 0 };
        let mut list: Vec<(u32, usize)> = vec![];
        for _ in 0..n {
            let (Some(num), Some(at)) = (r.int(), r.int()) else { break };
            list.push((num, first.saturating_add(at as usize).min(data.len())));
        }
        self.packed.push(data);
        let (src, len) = (self.packed.len(), self.packed[self.packed.len() - 1].len());
        for (k, &(num, at)) in list.iter().enumerate() {
            let end = list.get(k + 1).map_or(len, |e| e.1);
            // die Stellen steigen an; alles andere ist kaputt
            if end >= at {
                self.objs.insert(num, Obj { src, at: (at, end), stream: None });
            }
        }
    }
    /// wie `unpack`, mit einer Grenze für alles zusammen
    fn unpack(&self, r: &Raw) -> Option<Vec<u8>> {
        if self.unpacked.get() > 4 * INFLATE_MAX {
            return None;
        }
        let d = unpack(&self.b[r.dict.0..r.dict.1], &self.b[r.data.0..r.data.1])?;
        self.unpacked.set(self.unpacked.get() + d.len());
        Some(d)
    }
    fn parse(&self, o: &Obj) -> Option<Val> {
        let b: &[u8] = if o.src == 0 { self.b } else { &self.packed[o.src - 1] };
        Read { b: &b[o.at.0..o.at.1], i: 0 }.val(0)
    }
    fn obj(&self, n: u32) -> Option<Rc<Val>> {
        if let Some(v) = self.read.borrow().get(&n) {
            return v.clone();
        }
        let v = self.objs.get(&n).and_then(|o| self.parse(o)).map(Rc::new);
        self.read.borrow_mut().insert(n, v.clone());
        v
    }
    /// Verweisen folgen
    fn follow(&self, v: &Val) -> Option<Rc<Val>> {
        let mut v = Rc::new(v.clone());
        for _ in 0..20 {
            let Val::Ref(n) = *v else { return Some(v) };
            v = self.obj(n)?;
        }
        None
    }
    /// Angabe einer Seite, sonst die der Gruppe von Seiten darüber
    fn inherited(&self, page: &Rc<Val>, k: &[u8]) -> Option<Rc<Val>> {
        let mut p = page.clone();
        for _ in 0..60 {
            if let Some(v) = p.get(k) {
                return self.follow(v);
            }
            p = self.follow(p.get(b"Parent")?)?;
        }
        None
    }
    /// Alle Seiten mit den Nummern ihrer Inhalts-Streams, in der Reihenfolge der Liste
    fn pages(&self) -> Vec<(Rc<Val>, Vec<u32>)> {
        let mut out = vec![];
        for o in self.objs.values().filter(|o| o.stream.is_none()) {
            let Some(v) = self.parse(o).filter(|v| v.is(b"Type", b"Page")) else { continue };
            let is_stream = |n: &u32| self.objs.get(n).is_some_and(|o| o.stream.is_some());
            let list = match v.get(b"Contents") {
                Some(Val::Ref(n)) if is_stream(n) => vec![*n],
                Some(c) => match self.follow(c).as_deref() {
                    Some(Val::Arr(a)) => a.iter().filter_map(|v| if let Val::Ref(n) = v { Some(*n) } else { None }).filter(is_stream).collect(),
                    _ => vec![],
                },
                None => vec![],
            };
            out.push((Rc::new(v), list));
        }
        out
    }
    /// Punkte der Seite → mm. /Rotate dreht im Uhrzeigersinn: Danach liegt die Ecke unten links wieder bei 0/0
    fn page_matrix(&self, page: &Rc<Val>) -> Mat {
        let num = |v: Option<Rc<Val>>| if let Some(Val::Num(n)) = v.as_deref() { Some(*n) } else { None };
        let unit = num(page.get(b"UserUnit").and_then(|v| self.follow(v))).filter(|u| *u > 0.0 && u.is_finite()).unwrap_or(1.0);
        let k = PT_TO_MM * unit;
        let turn = num(self.inherited(page, b"Rotate")).filter(|r| r % 90.0 == 0.0).map_or(0, |r| (r / 90.0).rem_euclid(4.0) as u32);
        let b: [f64; 4] = self.inherited(page, b"MediaBox").and_then(|v| v.nums()).unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let (x0, y0, x1, y1) = (b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3]));
        match turn {
            1 => [0.0, -1.0, 1.0, 0.0, -y0, x1],
            2 => [-1.0, 0.0, 0.0, -1.0, x1, y1],
            3 => [0.0, 1.0, -1.0, 0.0, y1, -x0],
            _ => return [k, 0.0, 0.0, k, 0.0, 0.0],
        }
        .map(|v| v * k)
    }
    /// Namen der Gruppen und Bilder in /Resources, dazu die der ausgeblendeten Ebenen
    fn names(&self, res: Option<&Val>) -> Option<Names> {
        let res = self.follow(res?)?;
        let list = |k: &[u8]| res.get(k).and_then(|v| self.follow(v)).and_then(|x| if let Val::Dict(d) = &*x { Some(d.clone()) } else { None });
        let (x, p) = (list(b"XObject"), if self.off.is_empty() { None } else { list(b"Properties") });
        if x.is_none() && p.is_none() {
            return None;
        }
        Some(Rc::new(Named {
            objects: x.into_iter().flatten().filter_map(|(k, v)| if let Val::Ref(n) = v { Some((k, n)) } else { None }).collect(),
            dark: p.into_iter().flatten().filter(|(_, v)| self.dark(v)).map(|(k, _)| k).collect(),
        }))
    }
    /// Rand der Seite in mm
    fn page_box(&self, page: &Rc<Val>, m: &Mat) -> Vec<Pt> {
        let b: [f64; 4] = self.inherited(page, b"MediaBox").and_then(|v| v.nums()).unwrap_or([0.0, 0.0, 612.0, 792.0]);
        [(0, 1), (2, 1), (2, 3), (0, 3)].map(|(x, y)| mat_apply(m, b[x], b[y])).to_vec()
    }
}
/// Nummer in „12 0 obj“ (q = Stelle von „obj“) und wo sie anfängt
fn number_before(b: &[u8], q: usize) -> Option<(u32, usize)> {
    let back = |mut i: usize, f: &dyn Fn(u8) -> bool| {
        while i > 0 && f(b[i - 1]) {
            i -= 1;
        }
        i
    };
    let digit = |c: u8| c.is_ascii_digit();
    let gen_end = back(q, &gap);
    let gen = back(gen_end, &digit);
    let end = back(gen, &gap);
    let at = back(end, &digit);
    if gen == gen_end || end == gen || at == end || end - at > 10 {
        return None;
    }
    Some((std::str::from_utf8(&b[at..end]).ok()?.parse().ok()?, at))
}

pub fn parse_pdf(bytes: &[u8]) -> Parsed {
    let mut res = Parsed { kind: "pdf", paths: vec![], contents: 0, text_blocks: 0, skipped_filters: 0, missing: 0, off_page: 0, clipped: 0, hidden: 0 };
    if !bytes.starts_with(b"%PDF") {
        res.kind = if bytes.starts_with(b"%!PS") { "postscript" } else { "notpdf" };
        return res;
    }
    let file = File::new(bytes);
    let pages = file.pages();
    // Stream → Seite (die erste gilt); mehrere Streams einer Seite sind ein Inhalt: Stream → Seiten, die daraus zusammengesetzt sind
    let mut page_of: HashMap<u32, usize> = HashMap::new();
    let mut joined: HashMap<u32, Vec<usize>> = HashMap::new();
    for (k, (_, list)) in pages.iter().enumerate() {
        for n in list {
            page_of.entry(*n).or_insert(k);
            if list.len() > 1 {
                joined.entry(*n).or_default().push(k);
            }
        }
    }
    let mut done = vec![false; pages.len()];
    let mut run = Run { f: &file, out: vec![], text_blocks: 0, missing: 0, work: 0, points: 0, forms: HashMap::new(), open: vec![], lost: false, clipped: 0, hidden: 0, page: None, shaded: vec![] };
    let contents = Cell::new(0);
    let mut stray: Vec<&Raw> = vec![];
    let mut go = |data: &[u8], page: Option<usize>| {
        let draws = looks_like_drawing(data);
        // Streams, auf die keine Seite zeigt (nur wenn die Seiten selbst leer sind, siehe unten): ohne die Gruppen darin
        run.lost = page.is_none() && !pages.is_empty();
        // eine Seite kann auch nur aus Gruppen bestehen
        if !draws && (run.lost || !(file.forms && find(data, b"Do", 0).is_some() || find(data, b"sh", 0).is_some() && find(data, b"W", 0).is_some())) {
            return;
        }
        let before = run.out.len();
        let page = page.map(|k| &pages[k].0);
        let m = page.map_or([PT_TO_MM, 0.0, 0.0, PT_TO_MM, 0.0, 0.0], |p| file.page_matrix(p));
        let names = if file.forms || !file.off.is_empty() { page.and_then(|p| file.inherited(p, b"Resources")).and_then(|r| file.names(Some(&r))) } else { None };
        run.page = page.map(|p| file.page_box(p, &m));
        run.content(data, m, names.as_ref(), &Clip::default(), false);
        run.drop_repeated_ends();
        run.add_shaded(before);
        contents.set(contents.get() + usize::from(draws || run.out.len() > before));
    };
    for raw in &file.raws {
        if let Some(groups) = raw.num.and_then(|n| joined.get(&n)) {
            for &k in groups {
                if std::mem::replace(&mut done[k], true) {
                    continue;
                }
                let mut all: Vec<u8> = Vec::new();
                for r in pages[k].1.iter().filter_map(|n| file.objs.get(n)?.stream.as_ref()) {
                    match unpack(&bytes[r.dict.0..r.dict.1], &bytes[r.data.0..r.data.1]) {
                        Some(d) if all.len() + d.len() <= 2 * INFLATE_MAX => {
                            all.extend(d);
                            all.push(b'\n');
                        }
                        _ => res.skipped_filters += 1,
                    }
                }
                go(&all, Some(k));
            }
            continue;
        }
        let dict = &bytes[raw.dict.0..raw.dict.1];
        if skip_dict(dict) {
            continue;
        }
        let page = raw.num.and_then(|n| page_of.get(&n)).copied();
        if page.is_none() && !pages.is_empty() {
            stray.push(raw);
            continue;
        }
        match unpack(dict, &bytes[raw.data.0..raw.data.1]) {
            Some(d) => go(&d, page),
            None => res.skipped_filters += 1,
        }
    }
    // was auf keiner Seite liegt, zeigt auch kein anderes Programm: nur nehmen, wenn die Seiten nichts hergeben
    let empty = contents.get() == 0;
    for raw in stray {
        match unpack(&bytes[raw.dict.0..raw.dict.1], &bytes[raw.data.0..raw.data.1]) {
            Some(d) if empty => go(&d, None),
            // Buchstaben eigener Schriften (Type 3) fangen mit d0 oder d1 an
            Some(d) => res.off_page += usize::from(looks_like_drawing(&d) && !d[..d.len().min(120)].split(|b| gap(*b)).any(|w| matches!(w, b"d0" | b"d1"))),
            None => res.skipped_filters += usize::from(empty),
        }
    }
    (res.paths, res.contents, res.text_blocks, res.missing) = (run.out, contents.get(), run.text_blocks, run.missing);
    (res.clipped, res.hidden) = (run.clipped, run.hidden);
    res
}

#[derive(Clone, Copy)]
enum Op {
    Num(f64),
    /// Name, von – bis
    Name(usize, usize),
    Other,
}

/// Gruppe (Form XObject): Befehle, Matrix, ihre Namen
struct Form {
    data: Vec<u8>,
    m: Mat,
    names: Option<Names>,
    /// /BBox: nur dieser Ausschnitt ist zu sehen
    bbox: Option<[f64; 4]>,
    /// die ganze Gruppe liegt auf einer ausgeblendeten Ebene
    dark: bool,
}
#[derive(Clone)]
enum Kind {
    Form(Rc<Form>),
    /// ein Bild: wird nicht gezeichnet
    Image,
    Broken,
}
/// Zeichenbefehle ausführen: Pfade in mm und was dabei übersprungen wurde
struct Run<'a> {
    f: &'a File<'a>,
    out: Vec<Path>,
    text_blocks: usize,
    missing: usize,
    work: usize,
    points: usize,
    forms: HashMap<u32, Kind>,
    /// Gruppen, in denen wir gerade sind
    open: Vec<u32>,
    /// der Stream gehört zu keiner Seite
    lost: bool,
    clipped: usize,
    hidden: usize,
    /// Rand der Seite in mm
    page: Option<Vec<Pt>>,
    /// Flächen mit Farbverlauf (`sh`)
    shaded: Vec<Vec<Pt>>,
}
/// was `q` merkt: Matrix und Masken
type State = (Mat, Clip);

impl Run<'_> {
    fn load(&self, n: u32) -> Kind {
        let Some(d) = self.f.obj(n) else { return Kind::Broken };
        if !d.is(b"Subtype", b"Form") {
            return if matches!(d.get(b"Subtype"), Some(Val::Name(_))) { Kind::Image } else { Kind::Broken };
        }
        let Some(data) = self.f.objs.get(&n).and_then(|o| o.stream.as_ref()).and_then(|r| self.f.unpack(r)) else { return Kind::Broken };
        let m = d.get(b"Matrix").and_then(|v| self.f.follow(v)).and_then(|v| v.nums()).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let bbox = d.get(b"BBox").and_then(|v| self.f.follow(v)).and_then(|v| v.nums());
        Kind::Form(Rc::new(Form { data, m, names: self.f.names(d.get(b"Resources")), bbox, dark: d.get(b"OC").is_some_and(|v| self.f.dark(v)) }))
    }
    /// `/Name Do`: eine Gruppe mitzeichnen
    fn form(&mut self, name: &[u8], ctm: &Mat, names: Option<&Names>, clip: &Clip, dark: bool) {
        if !self.f.forms || self.lost {
            return;
        }
        let Some(&n) = names.and_then(|l| l.objects.get(&plain_name(name))) else {
            self.missing += 1;
            return;
        };
        if self.open.contains(&n) {
            return; // ruft sich selbst auf
        }
        let kind = match self.forms.get(&n) {
            Some(k) => k.clone(),
            None => {
                let k = self.load(n);
                self.forms.insert(n, k.clone());
                k
            }
        };
        match kind {
            Kind::Form(f) if self.open.len() < FORM_DEPTH && self.work < FORM_WORK && self.points < FORM_POINTS => {
                self.work += f.data.len() + 100;
                self.open.push(n);
                let m = mat_mul(ctm, &f.m);
                let clip = match f.bbox {
                    Some(b) => clip.and(&[[(0, 1), (2, 1), (2, 3), (0, 3)].map(|(x, y)| mat_apply(&m, b[x], b[y])).to_vec()], false),
                    None => clip.clone(),
                };
                // alte Dateien: Fehlen der Gruppe eigene Namen, gelten die der Seite
                self.content(&f.data, m, f.names.as_ref().or(names), &clip, dark || f.dark);
                self.open.pop();
            }
            Kind::Image => {}
            _ => self.missing += 1,
        }
    }
    #[allow(unused_assignments)] // start_sub! setzt cx/cy wie startSub() im TypeScript, auch wo sie gleich danach neu gesetzt werden
    fn content(&mut self, src: &[u8], base: Mat, names: Option<&Names>, clip: &Clip, dark: bool) {
        let mut stack: Vec<State> = Vec::new();
        let mut ctm: Mat = base;
        let mut clip = clip.clone();
        // W oder W*: gilt nach dem nächsten Malbefehl
        let mut mask: Option<bool> = None;
        // offene Klammern BMC/BDC … EMC: ausgeblendete Ebene?
        let mut marks: Vec<bool> = Vec::new();
        let mut ops: Vec<Op> = Vec::new();
        let mut subpaths: Vec<Path> = Vec::new();
        let mut cur: Option<Vec<Pt>> = None;
        let (mut cx, mut cy, mut sx, mut sy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut in_text = false;
        let delim = |b: u8| ws(b) || b"/[]()<>{}%".contains(&b);
        let len = src.len();
        let mut i = 0;
        while i < len {
            let ch = src[i];
            if matches!(ch, b' ' | b'\n' | b'\r' | b'\t' | 0x0C | 0) {
                i += 1;
                continue;
            }
            if ch == b'%' {
                while i < len && src[i] != b'\n' && src[i] != b'\r' {
                    i += 1;
                }
                continue;
            }
            if ch == b'(' {
                let mut depth = 1;
                i += 1;
                while i < len && depth > 0 {
                    if src[i] == b'\\' {
                        i += 2;
                    } else {
                        if src[i] == b'(' {
                            depth += 1;
                        } else if src[i] == b')' {
                            depth -= 1;
                        }
                        i += 1;
                    }
                }
                ops.push(Op::Other);
                continue;
            }
            if ch == b'<' {
                if src.get(i + 1) == Some(&b'<') {
                    let mut depth = 1;
                    i += 2;
                    while i < len && depth > 0 {
                        if src[i..].starts_with(b"<<") {
                            depth += 1;
                            i += 2;
                        } else if src[i..].starts_with(b">>") {
                            depth -= 1;
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                } else {
                    i = find(src, b">", i).map_or(len, |e| e + 1);
                }
                ops.push(Op::Other);
                continue;
            }
            if ch == b'[' || ch == b']' {
                i += 1;
                continue;
            }
            let mut j = i + usize::from(ch == b'/');
            while j < len && !delim(src[j]) {
                j += 1;
            }
            if ch == b'/' {
                ops.push(Op::Name(i + 1, j));
                i = j;
                continue;
            }
            if j == i {
                // ein einzelnes Trennzeichen wie ")" oder 0xA0: überspringen (wie pdfParse.ts)
                i += 1;
                continue;
            }
            let tok = &src[i..j];
            i = j;
            if is_number(tok) {
                ops.push(Op::Num(parse_float(std::str::from_utf8(tok).unwrap_or(""))));
                continue;
            }
            if in_text {
                if tok == b"ET" {
                    in_text = false;
                }
                ops.clear();
                continue;
            }
            let n = |k: usize| match ops.len().checked_sub(k).map(|p| ops[p]) {
                Some(Op::Num(v)) => v,
                _ => f64::NAN,
            };
            let t = |m: &Mat, x: f64, y: f64| mat_apply(m, x, y);
            macro_rules! start_sub {
                ($x:expr, $y:expr) => {{
                    let (x, y) = ($x, $y);
                    if let Some(c) = cur.take().filter(|c| c.len() >= 2) {
                        subpaths.push(Path { pts: c, closed: false });
                    }
                    cur = Some(vec![t(&ctm, x, y)]);
                    cx = x;
                    sx = x;
                    cy = y;
                    sy = y;
                }};
            }
            match tok {
                b"q" => stack.push((ctm, clip.clone())),
                b"Q" => {
                    if let Some(s) = stack.pop() {
                        (ctm, clip) = s;
                    }
                }
                b"W" => mask = Some(false),
                b"W*" => mask = Some(true),
                b"BMC" => marks.push(false),
                b"BDC" => marks.push(match ops.as_slice() {
                    [.., Op::Name(a, b), Op::Name(c, d)] if &src[*a..*b] == b"OC" => names.is_some_and(|l| l.dark.contains(&plain_name(&src[*c..*d]))),
                    _ => false,
                }),
                b"EMC" => drop(marks.pop()),
                b"sh" if !dark && !marks.contains(&true) => {
                    let page = self.page.as_ref();
                    self.shaded.extend(clip.outline(page));
                }
                b"cm" => ctm = mat_mul(&ctm, &[n(6), n(5), n(4), n(3), n(2), n(1)]),
                b"m" => start_sub!(n(2), n(1)),
                b"l" => {
                    if cur.is_none() {
                        start_sub!(cx, cy);
                    }
                    cx = n(2);
                    cy = n(1);
                    let p = t(&ctm, cx, cy);
                    cur.as_mut().unwrap().push(p);
                }
                b"c" | b"v" | b"y" => {
                    if cur.is_none() {
                        start_sub!(cx, cy);
                    }
                    let (p1, p2, p3) = match tok {
                        b"c" => (Pt { x: n(6), y: n(5) }, Pt { x: n(4), y: n(3) }, Pt { x: n(2), y: n(1) }),
                        b"v" => (Pt { x: cx, y: cy }, Pt { x: n(4), y: n(3) }, Pt { x: n(2), y: n(1) }),
                        _ => (Pt { x: n(4), y: n(3) }, Pt { x: n(2), y: n(1) }, Pt { x: n(2), y: n(1) }),
                    };
                    let (a, b, c, d) = (t(&ctm, cx, cy), t(&ctm, p1.x, p1.y), t(&ctm, p2.x, p2.y), t(&ctm, p3.x, p3.y));
                    let pts = flatten_cubic(a, b, c, d, CURVE_TOL);
                    self.points += pts.len();
                    cur.as_mut().unwrap().extend(pts);
                    cx = p3.x;
                    cy = p3.y;
                }
                b"h" => {
                    if let Some(c) = cur.take().filter(|c| c.len() >= 2) {
                        subpaths.push(Path { pts: c, closed: true });
                    }
                    cx = sx;
                    cy = sy;
                }
                b"re" => {
                    if let Some(c) = cur.take().filter(|c| c.len() >= 2) {
                        subpaths.push(Path { pts: c, closed: false });
                    }
                    let (x, y, w, h) = (n(4), n(3), n(2), n(1));
                    subpaths.push(Path { pts: vec![t(&ctm, x, y), t(&ctm, x + w, y), t(&ctm, x + w, y + h), t(&ctm, x, y + h)], closed: true });
                    cx = x;
                    sx = x;
                    cy = y;
                    sy = y;
                }
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" => {
                    if matches!(tok, b"s" | b"b" | b"b*") {
                        if let Some(c) = cur.take_if(|c| c.len() >= 2) {
                            subpaths.push(Path { pts: c, closed: true });
                        }
                    }
                    if let Some(c) = cur.take().filter(|c| c.len() >= 2) {
                        subpaths.push(Path { pts: c, closed: false });
                    }
                    let new_mask = mask.take().filter(|_| !subpaths.is_empty()).map(|even_odd| clip.and(&subpaths.iter().map(|p| p.pts.clone()).collect::<Vec<_>>(), even_odd));
                    // n = nur Schnittmaske -> nicht übernehmen
                    if tok == b"n" {
                        subpaths.clear();
                    } else if dark || marks.contains(&true) {
                        self.hidden += subpaths.len();
                        subpaths.clear();
                    } else {
                        self.paint(&mut subpaths, &clip, match tok {
                            b"S" | b"s" => Paint::Line,
                            _ => Paint::Fill(tok.ends_with(b"*")),
                        });
                    }
                    clip = new_mask.unwrap_or(clip);
                }
                b"BT" => {
                    in_text = true;
                    self.text_blocks += 1;
                }
                b"Do" => {
                    if let Some(&Op::Name(a, b)) = ops.last() {
                        self.form(&src[a..b], &ctm, names, &clip, dark || marks.contains(&true));
                    }
                }
                b"BI" => i = find(src, b"EI", i).map_or(len, |e| e + 2), // eingebettetes Bild
                _ => {}
            }
            ops.clear();
        }
    }
    /// Pfade eines Malbefehls übernehmen, soweit die Masken sie zeigen
    fn paint(&mut self, list: &mut Vec<Path>, clip: &Clip, how: Paint) {
        if !clip.is_none() {
            let shapes: Vec<(Vec<Pt>, bool)> = list.iter().map(|p| (p.pts.clone(), p.closed)).collect();
            if let Some(cut) = clip.cut(&shapes, how) {
                self.clipped += 1;
                self.points += cut.iter().map(|p| p.0.len()).sum::<usize>();
                self.out.extend(cut.into_iter().map(|(pts, closed)| Path { pts, closed }));
                list.clear();
            }
        }
        self.out.append(list);
    }
    /// Farbverläufe: ihr Rand gehört dazu, außer dieselbe Form ist schon da (Rand und Füllung sind oft zwei Befehle)
    fn add_shaded(&mut self, from: usize) {
        let frame = |p: &[Pt]| p.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
        let same = |a: &[f64; 4], b: &[f64; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02);
        let mut have: Vec<([f64; 4], f64)> = self.out[from.min(self.out.len())..].iter().filter(|p| p.closed).map(|p| (frame(&p.pts), area(&p.pts))).collect();
        for pts in std::mem::take(&mut self.shaded) {
            let new = (frame(&pts), area(&pts));
            if new.1 > 0.0 && !have.iter().any(|h| same(&h.0, &new.0) && (h.1 - new.1).abs() <= 0.02 * new.1) {
                have.push(new);
                self.out.push(Path { pts, closed: true });
            }
        }
    }
    /// Geschlossene Pfade: doppelten Endpunkt entfernen (über alle bisher gefundenen, wie im TypeScript)
    fn drop_repeated_ends(&mut self) {
        for p in self.out.iter_mut() {
            if p.closed && p.pts.len() > 2 {
                let (a, b) = (p.pts[0], p.pts[p.pts.len() - 1]);
                if hypot2(a.x - b.x, a.y - b.y) < 1e-6 {
                    p.pts.pop();
                }
            }
        }
    }
}

fn area(p: &[Pt]) -> f64 {
    ((0..p.len()).map(|i| (&p[i], &p[(i + 1) % p.len()])).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>() / 2.0).abs()
}

/// `/^[-+]?(\d+\.?\d*|\.\d+)$/`
fn is_number(t: &[u8]) -> bool {
    let s = usize::from(matches!(t.first(), Some(b'-' | b'+')));
    let r = &t[s..];
    let digits = r.iter().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &r[digits..];
        rest.is_empty() || (rest[0] == b'.' && rest[1..].iter().all(|b| b.is_ascii_digit()))
    } else {
        r.len() > 1 && r[0] == b'.' && r[1..].iter().all(|b| b.is_ascii_digit())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn small_pieces() {
        assert_eq!(ascii85(b"<~87cURD]i,\"Ebo80~>"), b"Hello World!");
        assert_eq!(ascii_hex(b"48 65 6c6C6\n"), b"Hell`");
        assert!(is_number(b"-1.") && is_number(b".5") && !is_number(b".") && !is_number(b"1e5") && !is_number(b"+"));
        assert_eq!(filters(b"obj << /Length 5 /Filter [ /A85 /FlateDecode ] >>"), ["/A85", "/FlateDecode"]);
    }

    /// PDF aus fertigen Objekten: Nummer, Angaben, bei Streams die Daten
    fn pdf(objs: &[(u32, &str, Option<&[u8]>)]) -> Vec<u8> {
        let mut b = b"%PDF-1.5\n".to_vec();
        for (n, dict, data) in objs {
            b.extend(format!("{n} 0 obj\n{dict}\n").as_bytes());
            if let Some(d) = data {
                b.extend(b"stream\n");
                b.extend(*d);
                b.extend(b"\nendstream\n");
            }
            b.extend(b"endobj\n");
        }
        b
    }
    fn zip(d: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        z.write_all(d).unwrap();
        z.finish().unwrap()
    }
    /// alle Punkte in 1/72 Zoll, auf zwei Stellen
    fn pts(p: &Parsed) -> Vec<Vec<(f64, f64)>> {
        let r = |v: f64| (v / PT_TO_MM * 100.0).round() / 100.0 + 0.0;
        p.paths.iter().map(|q| q.pts.iter().map(|a| (r(a.x), r(a.y))).collect()).collect()
    }

    #[test]
    fn checksum_that_ends_like_a_line_break() {
        // so lange andere Zahlen, bis die Prüfsumme auf 0x0A bzw. 0x0D endet
        for last in [10u8, 13] {
            let (src, z) = (0..5000).map(|i| format!("0 0 m {} 5 l{}S", i % 100, " ".repeat(1 + i / 100))).map(|s| (s.clone(), zip(s.as_bytes()))).find(|(_, z)| z.last() == Some(&last)).unwrap();
            for tail in ["", "\n", "\r\n", "\n\n\r\n"] {
                let mut d = z.clone();
                d.extend(tail.as_bytes());
                let p = parse_pdf(&pdf(&[(1, "<< /Filter /FlateDecode >>", Some(&d))]));
                assert_eq!((p.paths.len(), p.skipped_filters), (1, 0), "{src} {tail:?}");
            }
        }
        assert_eq!(parse_pdf(&pdf(&[(1, "<< /Filter /FlateDecode >>", Some(&[&zip(b"0 0 m 5 5 l S")[..], b"\nx"].concat()))])).skipped_filters, 1);
    }

    #[test]
    fn several_streams_of_a_page_are_one_drawing() {
        // Matrix im ersten, Zeichnung in den anderen (in der Datei verkehrt herum), ein Befehl über die Grenze hinweg
        let page = "<< /Type /Page /MediaBox [0 0 200 100] /Contents [4 0 R 3 0 R 2 0 R] >>";
        let want = [vec![(10.0, 20.0), (30.0, 20.0)], vec![(0.0, 0.0), (1.0, 1.0)]];
        let parts: [(u32, &str, Option<&[u8]>); 3] = [(2, "<< >>", Some(b"l S Q 0 0 m 1 1 l S")), (3, "<< >>", Some(b"0 0 m 10 0")), (4, "<< >>", Some(b"q 2 0 0 2 10 20 cm"))];
        let p = parse_pdf(&pdf(&[parts[0], parts[1], parts[2], (1, page, None)]));
        assert_eq!((pts(&p), p.contents), (want.to_vec(), 1));
        // die Liste steht als eigenes Objekt da, und die Seite in einem gepackten Objekt-Stream
        let (a, b) = ("<</Type/Page/Contents 6 0 R>>", "[4 0 R 3 0 R 2 0 R]");
        let packed = zip(format!("1 0 6 {} {a} {b}", a.len() + 1).as_bytes());
        let first = format!("1 0 6 {} ", a.len() + 1).len();
        let p = parse_pdf(&pdf(&[parts[0], parts[1], parts[2], (9, &format!("<</Type/ObjStm/N 2/First {first}/Filter/FlateDecode>>"), Some(&packed))]));
        assert_eq!((pts(&p), p.contents), (want.to_vec(), 1));
        // zwei Seiten mit je einem Stream bleiben zwei Zeichnungen
        let p = parse_pdf(&pdf(&[(1, "<</Type/Page/Contents 3 0 R>>", None), (2, "<</Type/Page/Contents[4 0 R]>>", None), (3, "<<>>", Some(b"q 2 0 0 2 0 0 cm 1 1 m 2 2 l S")), (4, "<<>>", Some(b"1 1 m 2 2 l S"))]));
        assert_eq!((pts(&p), p.contents), (vec![vec![(2.0, 2.0), (4.0, 4.0)], vec![(1.0, 1.0), (2.0, 2.0)]], 2));
    }

    /// Hidden Illustrator layers and old versions lie on no page: left out and counted, unless the pages are empty
    /// eine Seite 200 × 200 mm mit diesem Inhalt; `more` sind weitere Objekte ab Nummer 10, `res` steht in /Resources
    fn page(content: &str, res: &str, more: &[(u32, &str, Option<&[u8]>)]) -> Parsed {
        let k = 72.0 / 25.4;
        let body = format!("{k} 0 0 {k} 0 0 cm {content}");
        let dict = format!("<< /Type /Page /MediaBox [0 0 {0} {0}] /Contents 3 0 R /Resources << {res} >> >>", 200.0 * k);
        let mut objs: Vec<(u32, &str, Option<&[u8]>)> = vec![(2, &dict, None), (3, "<< >>", Some(body.as_bytes()))];
        objs.extend_from_slice(more);
        parse_pdf(&pdf(&objs))
    }
    fn boxes(p: &Parsed) -> Vec<[i32; 4]> {
        let r = |v: f64| v.round() as i32;
        p.paths.iter().map(|p| p.pts.iter().fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |b, q| [b[0].min(r(q.x)), b[1].min(r(q.y)), b[2].max(r(q.x)), b[3].max(r(q.y))])).collect()
    }

    #[test]
    fn masks_show_only_what_the_page_shows() {
        // Seitenrand als Maske, wie ihn fast jedes Programm schreibt: nichts ändert sich
        let p = page("0 0 200 200 re W n 10 10 50 50 re f 1 1 m 9 9 l S", "", &[]);
        assert_eq!((boxes(&p), p.clipped, p.paths[0].pts.len()), (vec![[10, 10, 60, 60], [1, 1, 9, 9]], 0, 4));
        // halb verdeckt; nach Q gilt die Maske nicht mehr
        let p = page("q 0 0 30 30 re W* n 10 10 50 50 re f 10 20 m 90 20 l S 40 40 5 5 re f Q 40 40 5 5 re f", "", &[]);
        assert_eq!((boxes(&p), p.clipped), (vec![[10, 10, 30, 30], [10, 20, 30, 20], [40, 40, 45, 45]], 3));
        assert!(p.paths[0].closed && !p.paths[1].closed);
        // W gilt erst nach dem Malbefehl, und der Pfad selbst wird gemalt
        let p = page("0 0 30 30 re W f 20 20 50 50 re f", "", &[]);
        assert_eq!((boxes(&p), p.clipped), (vec![[0, 0, 30, 30], [20, 20, 30, 30]], 1));
        // W ohne Pfad ist keine Maske
        assert_eq!(boxes(&page("W n 5 5 10 10 re S", "", &[])), [[5, 5, 15, 15]]);
        // eine Gruppe zeigt nur ihren Kasten
        let f = "<< /Subtype /Form /BBox [0 0 20 20] /Matrix [1 0 0 1 100 0] >>";
        let p = page("/F Do 7 7 1 1 re f", "/XObject << /F 10 0 R >>", &[(10, f, Some(b"10 10 90 5 re f 50 50 5 5 re f"))]);
        assert_eq!((boxes(&p), p.clipped), (vec![[110, 10, 120, 15], [7, 7, 8, 8]], 2));
    }

    #[test]
    fn colour_gradients_have_an_outline() {
        let p = page("q 10 10 m 60 10 l 60 40 l h W n /S sh Q", "", &[]);
        assert_eq!((boxes(&p), p.contents, p.clipped), (vec![[10, 10, 60, 40]], 1, 0));
        // derselbe Rand noch einmal als Strich: nur einmal
        assert_eq!(boxes(&page("q 10 10 m 60 10 l 60 40 l h W n /S sh Q 10 10 m 60 10 l 60 40 l h S", "", &[])).len(), 1);
        // ein Verlauf über die ganze Seite ist Hintergrund
        let p = page("0 0 200 200 re W n /S sh 5 5 9 9 re f", "", &[]);
        assert_eq!(boxes(&p), [[5, 5, 14, 14]]);
        assert_eq!(page("0 0 200 200 re W n /S sh", "", &[]).paths.len(), 0);
    }

    #[test]
    fn hidden_layers_stay_out() {
        let res = "/Properties << /A 10 0 R /B 11 0 R /C 12 0 R >> /XObject << /F 13 0 R >>";
        let body = "/OC /A BDC 0 0 1 1 re f EMC /OC /B BDC 0 0 2 2 re f /X BMC 0 0 3 3 re f EMC /F Do EMC /OC /C BDC 0 0 4 4 re f EMC /Span << /MCID 0 >> BDC 0 0 5 5 re f EMC /F Do";
        let with = |d: &str| {
            let all = format!("<< /Type /Catalog /OCProperties << /OCGs [10 0 R 11 0 R] /D << {d} >> >> >>");
            let more: Vec<(u32, &str, Option<&[u8]>)> = vec![
                (10, "<< /Type /OCG >>", None),
                (11, "<< /Type /OCG >>", None),
                (12, "<< /Type /OCMD /OCGs [10 0 R 11 0 R] /P /AllOn >>", None),
                (13, "<< /Subtype /Form /OC 11 0 R >>", Some(b"0 0 6 6 re f")),
                (14, &all, None),
            ];
            let p = page(body, res, &more);
            (boxes(&p).iter().map(|b| b[2]).collect::<Vec<_>>(), p.hidden)
        };
        assert_eq!(with(""), (vec![1, 2, 3, 6, 4, 5, 6], 0));
        assert_eq!(with("/OFF [11 0 R]"), (vec![1, 5], 5));
        assert_eq!(with("/BaseState /OFF /ON [10 0 R]"), (vec![1, 5], 5));
        assert_eq!(with("/OFF [10 0 R]"), (vec![2, 3, 6, 5, 6], 2));
    }

    /// zum Prüfen: LZW packen, wie es alte Programme taten
    fn pack_lzw(data: &[u8], early: bool) -> Vec<u8> {
        let (mut bits, mut out): (Vec<bool>, Vec<u8>) = (vec![], vec![]);
        let mut put = |code: usize, wide: u32| bits.extend((0..wide).rev().map(|k| code >> k & 1 == 1));
        let width = |next: usize| if next >= 2048 { 12 } else if next >= 1024 { 11 } else if next >= 512 { 10 } else { 9 };
        let (mut list, mut wide): (HashMap<Vec<u8>, usize>, u32) = (HashMap::new(), 9);
        let code = |l: &HashMap<Vec<u8>, usize>, w: &[u8]| if w.len() == 1 { usize::from(w[0]) } else { l[w] };
        put(256, 9);
        let mut word: Vec<u8> = vec![];
        for &b in data {
            let mut next = word.clone();
            next.push(b);
            if next.len() == 1 || list.contains_key(&next) {
                word = next;
                continue;
            }
            put(code(&list, &word), wide);
            list.insert(next, 258 + list.len());
            wide = width(257 + list.len() + usize::from(early));
            word = vec![b];
            if list.len() == 4096 - 260 {
                put(code(&list, &word), wide);
                put(256, width(258 + list.len() + usize::from(early)));
                list.clear();
                (wide, word) = (9, vec![]);
            }
        }
        if !word.is_empty() {
            put(code(&list, &word), wide);
            wide = width(258 + list.len() + usize::from(early));
        }
        put(257, wide);
        for c in bits.chunks(8) {
            out.push(c.iter().enumerate().fold(0, |b, (k, v)| b | u8::from(*v) << (7 - k)));
        }
        out
    }

    #[test]
    fn old_ways_to_pack() {
        // Beispiel aus der PDF-Beschreibung: 45 45 45 45 45 65 45 45 45 66
        assert_eq!(lzw(&[0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01], true).unwrap(), [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
        // lang genug für alle Breiten und mehrere volle Listen
        let long: Vec<u8> = (0..120_000u32).flat_map(|i| format!("{} {} l ", i * 7919 % 1000, i * 31 % 77).into_bytes()).collect();
        for early in [true, false] {
            assert!(lzw(&pack_lzw(&long, early), early).unwrap() == long, "{early}");
        }
        assert!(lzw(&[0x80, 0x7F, 0xFF], true).is_none() && lzw(&[], true).is_none());
        assert_eq!(run_length(&[2, b'a', b'b', b'c', 254, b'x', 128, b'z']), b"abcxxx");
        assert!(run_length(&[200]).len() == 57 && run_length(&[5, b'a']) == b"a");
        let body = b"0 0 10 10 re f".to_vec();
        for (dict, data) in [("/Filter /LZWDecode", pack_lzw(&body, true)), ("/Filter [/LZWDecode] /DecodeParms [<< /EarlyChange 0 >>]", pack_lzw(&body, false)), ("/Filter /RunLengthDecode", [&[13][..], &body[..], &[128]].concat())] {
            let p = parse_pdf(&pdf(&[(3, &format!("<< {dict} >>"), Some(&data))]));
            assert_eq!((p.paths.len(), p.skipped_filters), (1, 0), "{dict}");
        }
    }

    #[test]
    fn drawings_on_no_page_are_left_out() {
        let page = (1, "<</Type/Page/Contents 2 0 R>>", None);
        let (stray, glyph): ((u32, &str, Option<&[u8]>), (u32, &str, Option<&[u8]>)) = ((3, "<<>>", Some(b"0 0 m 900 0 l S")), (4, "<<>>", Some(b"500 0 0 0 9 9 d1 0 0 m 9 9 l f")));
        let p = parse_pdf(&pdf(&[page, (2, "<<>>", Some(b"1 1 m 2 2 l S")), stray, glyph]));
        assert_eq!((pts(&p), p.contents, p.off_page), (vec![vec![(1.0, 1.0), (2.0, 2.0)]], 1, 1));
        let p = parse_pdf(&pdf(&[page, (2, "<<>>", Some(b"BT ET")), stray]));
        assert_eq!((pts(&p), p.contents, p.off_page), (vec![vec![(0.0, 0.0), (900.0, 0.0)]], 1, 0));
    }

    #[test]
    fn groups_are_drawn_where_they_are_used() {
        let page = "<</Type/Page/Contents 2 0 R/Resources 7 0 R>>";
        let names = "<</XObject<</x5 3 0 R/Im0 5 0 R/A#20b 4 0 R/No 88 0 R>>>>";
        let group: (u32, &str, Option<&[u8]>) = (3, "<</Type/XObject/Subtype/Form/BBox[0 0 9 9]/Matrix[1 0 0 1 5 0]/Resources<</XObject<</in 4 0 R>>>>>>", Some(b"0 0 m 1 0 l S /in Do"));
        let inner: (u32, &str, Option<&[u8]>) = (4, "<</Subtype /Form>>", Some(b"0 0 m 0 1 l S"));
        let image: (u32, &str, Option<&[u8]>) = (5, "<</Subtype/Image>>", Some(b"0 0 m 9 9 l S"));
        let all = |c: &'static [u8]| parse_pdf(&pdf(&[(1, page, None), (7, names, None), (2, "<<>>", Some(c)), group, inner, image]));
        let p = all(b"q 2 0 0 2 0 0 cm /x5 Do Q /Im0 Do /A#20b Do");
        assert_eq!(pts(&p), [vec![(10.0, 0.0), (12.0, 0.0)], vec![(10.0, 0.0), (10.0, 2.0)], vec![(0.0, 0.0), (0.0, 1.0)]]);
        assert_eq!((p.contents, p.missing), (1, 0));
        // nicht zu finden: sagen, dass etwas fehlt
        assert_eq!(all(b"0 0 m 1 1 l S /weg Do /No Do").missing, 2);
        // ohne jede Gruppe in der Datei ist es ein Bild
        assert_eq!(parse_pdf(&pdf(&[(2, "<<>>", Some(b"0 0 m 1 1 l S /weg Do"))])).missing, 0);
        // eine Gruppe mit unbekannter Packung fehlt auch
        let p = parse_pdf(&pdf(&[(1, page, None), (7, names, None), (2, "<<>>", Some(b"/x5 Do 0 0 m 1 1 l S")), (3, "<</Subtype/Form/Filter/LZWDecode>>", Some(b"xx"))]));
        assert_eq!((p.paths.len(), p.missing), (1, 1));
    }

    #[test]
    fn groups_that_multiply_end_quickly() {
        let t = std::time::Instant::now();
        // jede ruft die nächste zehnmal auf: 10^20; und eine, die sich selbst aufruft
        let mut o: Vec<(u32, String, Option<Vec<u8>>)> = vec![(1, "<</Type/Page/Contents 2 0 R/Resources<</XObject<</f 3 0 R/me 99 0 R>>>>>>".into(), None), (2, "<<>>".into(), Some(b"/me Do /f Do".to_vec()))];
        for k in 3..23 {
            o.push((k, format!("<</Subtype/Form/Resources<</XObject<</f {} 0 R>>>>>>", k + 1), Some([&b"0 0 m 1 1 l S "[..], &b"/f Do ".repeat(10)].concat())));
        }
        o.push((99, "<</Subtype/Form/Resources<</XObject<</me 99 0 R>>>>>>".into(), Some(b"5 5 m 6 6 l S /me Do".to_vec())));
        let p = parse_pdf(&pdf(&o.iter().map(|x| (x.0, x.1.as_str(), x.2.as_deref())).collect::<Vec<_>>()));
        assert!(p.missing > 0 && p.paths.len() < 2_000_000, "{} {}", p.missing, p.paths.len());
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
        // kaputte Angaben: kein Absturz
        for s in ["<</Type/Page/Contents[2 0 R", "<</Type/Page/Contents 1 0 R/Parent 1 0 R/Rotate 1 0 R>>", "<</Type/Page/MediaBox[1]/Rotate 90/Contents[2 0 R 2 0 R 77 0 R]", "<<<<[[((", "[[[[[[[[[["] {
            parse_pdf(&pdf(&[(1, &s.repeat(3), None), (2, "<</Type/ObjStm/N 9999999/First -5>>", Some(b"1 0 1 5 1 3 0 0 m 1 1 l S")), (3, s, Some(b"0 0 m 1 1 l S"))]));
        }
    }

    #[test]
    fn turned_pages_and_own_units() {
        let one = |page: &str, top: &str| pts(&parse_pdf(&pdf(&[(1, page, None), (5, top, None), (2, "<<>>", Some(b"20 10 m 60 10 l 60 30 l S"))]))).remove(0);
        let top = "<</Type/Pages/Kids[1 0 R]/MediaBox[10 0 210 100]>>";
        let page = |more: &str| format!("<</Type/Page/Parent 5 0 R/Contents 2 0 R{more}>>");
        assert_eq!(one(&page(""), top), [(20.0, 10.0), (60.0, 10.0), (60.0, 30.0)]);
        // Blatt 200 × 100, ab x = 10: im Uhrzeigersinn gedreht liegt die linke Kante oben
        assert_eq!(one(&page("/Rotate 90"), top), [(10.0, 190.0), (10.0, 150.0), (30.0, 150.0)]);
        assert_eq!(one(&page("/Rotate -90"), top), [(90.0, 10.0), (90.0, 50.0), (70.0, 50.0)]);
        assert_eq!(one(&page("/Rotate 180"), top), [(190.0, 90.0), (150.0, 90.0), (150.0, 70.0)]);
        assert_eq!(one(&page("/Rotate 45"), top), one(&page(""), top));
        // geerbt von der Gruppe der Seiten, und ein Punkt sind zwei
        assert_eq!(one(&page(""), &top.replace(">>", "/Rotate 90>>")), [(10.0, 190.0), (10.0, 150.0), (30.0, 150.0)]);
        assert_eq!(one(&page("/UserUnit 2"), top), [(40.0, 20.0), (120.0, 20.0), (120.0, 60.0)]);
    }

    #[test]
    fn same_result_as_typescript() {
        fn same(a: &Value, b: &Value, at: &str) {
            match (a, b) {
                (Value::Number(x), Value::Number(y)) => {
                    let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                    assert!(x == y || (x - y).abs() <= 1e-9, "{at}: {x} vs {y}");
                }
                (Value::Array(x), Value::Array(y)) => {
                    assert_eq!(x.len(), y.len(), "{at}: entries");
                    for (k, (p, q)) in x.iter().zip(y).enumerate() {
                        same(p, q, &format!("{at}[{k}]"));
                    }
                }
                (Value::Object(x), Value::Object(y)) => {
                    assert_eq!(x.len(), y.len(), "{at}: keys");
                    for (k, v) in x {
                        same(v, y.get(k).unwrap_or(&Value::Null), &format!("{at}.{k}"));
                    }
                }
                _ => assert_eq!(a, b, "{at}"),
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let cases: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("importpdf-cases.json")).unwrap()).unwrap();
        let cases = cases.as_array().unwrap();
        assert!(cases.len() >= 25, "only {} cases", cases.len());
        for c in cases {
            let hex = c["pdf"].as_str().unwrap().as_bytes();
            let bytes: Vec<u8> = hex.chunks(2).map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap()).collect();
            same(&c["want"], &serde_json::to_value(parse_pdf(&bytes)).unwrap(), c["name"].as_str().unwrap());
        }
        println!("{} PDF cases the same as pdfParse.ts", cases.len());
    }
}
