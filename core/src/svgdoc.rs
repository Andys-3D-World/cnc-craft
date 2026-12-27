//! SVG-DOKUMENT LESEN FÜR DAS FENSTER: die Datei als XML lesen und alle Formen herausholen.
//!
//! Früher las der Browser die Datei (DOMParser) und src/importers/svgImport.ts ging durch die Elemente. Beides steht
//! jetzt hier: ein strenger XML-Leser (Fehler wie beim Browser: nicht geschlossene oder vertauschte Elemente, doppelte
//! oder nicht in Anführungszeichen stehende Eigenschaften, unbekannte Kürzel und Entitäten, Text außerhalb), Entitäten
//! aus dem DOCTYPE (Illustrator), danach derselbe Gang wie vorher: Einheiten über width/height/viewBox, Gruppen, <use>
//! (mit Obergrenze), transform, path/rect/circle/ellipse/line/polyline/polygon, ausgeblendete Elemente, Ebenen (Inkscape).
//! Eingelesen wird, was zu sehen ist: Schnittmasken (clip-path) und der Rand eingebetteter Zeichnungen (<svg> in <svg>,
//! <symbol>) schneiden ab, deren viewBox zählt.
//! Pfad-Daten und transform rechnet importsvg.rs wie bisher. Gemeinsame Fälle mit dem alten Weg:
//! tests/fixtures/svgdoc-pinned.json.gz (Test in native/src/import.rs).
//!
//! Bewusst anders als der Browser: Entitäten, die sich selbst aufrufen, ergeben hier leeren Text (der Browser ebenso),
//! sehr viel ausgepackter Entitäten-Text (über 20 Mio. Zeichen) gilt als kaputte Datei.

use crate::gcodesim::{hypot2, js_space, mn, mx};
use crate::importclip::{self, Clip, Paint};
use crate::importdxf::parse_float;
use crate::importplt::{arc_segments, Pt, CURVE_TOL};
use crate::importsvg::{js_split, parse_path_data, parse_transform};
use crate::jsmath;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::rc::Rc;

// ===================================================================== XML

/// Ein Element: Name wie in der Datei (mit Kürzel), localName klein, Eigenschaften (Name wie in der Datei), Kinder
pub struct El {
    pub qname: String,
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<usize>,
    /// Text darin, nur bei <style>
    pub css: String,
}
impl El {
    /// getAttribute: nach dem Namen wie in der Datei
    pub fn get(&self, n: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str())
    }
}

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const MAX_EXPAND: usize = 20_000_000;
const MAX_ENT_DEPTH: usize = 40;

enum Ent {
    Int(Vec<char>),
    Ext,
}

struct Xml {
    els: Vec<El>,
    ents: HashMap<String, Ent>,
    ext_subset: bool,
    ns: Vec<(String, String)>,
    expanded: usize,
    open: Vec<String>,
}

type R<T> = Result<T, ()>;

fn is_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..)
}
fn is_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}
fn name_start(c: char) -> bool {
    matches!(c, ':' | 'A'..='Z' | '_' | 'a'..='z' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{2ff}'
        | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}' | '\u{200c}'..='\u{200d}' | '\u{2070}'..='\u{218f}'
        | '\u{2c00}'..='\u{2fef}' | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}'
        | '\u{10000}'..='\u{effff}')
}
fn name_char(c: char) -> bool {
    name_start(c) || matches!(c, '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}')
}
fn at(c: &[char], i: usize, s: &str) -> bool {
    let mut k = i;
    for ch in s.chars() {
        if c.get(k) != Some(&ch) {
            return false;
        }
        k += 1;
    }
    true
}
fn skip_ws(c: &[char], i: &mut usize) -> bool {
    let s = *i;
    while *i < c.len() && is_ws(c[*i]) {
        *i += 1;
    }
    *i > s
}
fn need_ws(c: &[char], i: &mut usize) -> R<()> {
    if skip_ws(c, i) {
        Ok(())
    } else {
        Err(())
    }
}
fn expect(c: &[char], i: &mut usize, s: &str) -> R<()> {
    if at(c, *i, s) {
        *i += s.chars().count();
        Ok(())
    } else {
        Err(())
    }
}
fn name(c: &[char], i: &mut usize) -> R<String> {
    if *i >= c.len() || !name_start(c[*i]) {
        return Err(());
    }
    let s = *i;
    while *i < c.len() && name_char(c[*i]) {
        *i += 1;
    }
    Ok(c[s..*i].iter().collect())
}
/// Text bis `end` (ohne), danach hinter `end`
fn until(c: &[char], i: &mut usize, end: &str) -> R<usize> {
    let mut j = *i;
    while j < c.len() {
        if at(c, j, end) {
            let s = j;
            *i = j + end.chars().count();
            return Ok(s);
        }
        j += 1;
    }
    Err(())
}
fn quoted(c: &[char], i: &mut usize) -> R<Vec<char>> {
    let q = *c.get(*i).ok_or(())?;
    if q != '"' && q != '\'' {
        return Err(());
    }
    *i += 1;
    let s = *i;
    while *i < c.len() && c[*i] != q {
        *i += 1;
    }
    if *i >= c.len() {
        return Err(());
    }
    *i += 1;
    Ok(c[s..*i - 1].to_vec())
}
/// &#…; (hinter dem &)
fn char_ref(c: &[char], i: &mut usize) -> R<char> {
    expect(c, i, "#")?;
    let hex = c.get(*i) == Some(&'x');
    if hex {
        *i += 1;
    }
    let s = *i;
    let mut v: u32 = 0;
    while *i < c.len() && c[*i] != ';' {
        let d = c[*i].to_digit(if hex { 16 } else { 10 }).ok_or(())?;
        v = v.checked_mul(if hex { 16 } else { 10 }).and_then(|v| v.checked_add(d)).ok_or(())?;
        *i += 1;
    }
    if *i == s || *i >= c.len() {
        return Err(());
    }
    *i += 1;
    char::from_u32(v).filter(|ch| is_char(*ch)).ok_or(())
}
fn predefined(n: &str) -> Option<char> {
    match n {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}
fn split_q(q: &str) -> R<(Option<&str>, &str)> {
    match q.find(':') {
        None => Ok((None, q)),
        Some(k) => {
            let (p, l) = (&q[..k], &q[k + 1..]);
            if p.is_empty() || l.is_empty() || l.contains(':') || !l.chars().next().is_some_and(|c| name_start(c)) {
                return Err(());
            }
            Ok((Some(p), l))
        }
    }
}

impl Xml {
    fn comment(&mut self, c: &[char], i: &mut usize) -> R<()> {
        *i += 4;
        while *i < c.len() {
            if at(c, *i, "--") {
                return if c.get(*i + 2) == Some(&'>') {
                    *i += 3;
                    Ok(())
                } else {
                    Err(())
                };
            }
            *i += 1;
        }
        Err(())
    }
    fn pi(&mut self, c: &[char], i: &mut usize) -> R<()> {
        *i += 2;
        let t = name(c, i)?;
        if t.eq_ignore_ascii_case("xml") {
            return Err(());
        }
        if at(c, *i, "?>") {
            *i += 2;
            return Ok(());
        }
        need_ws(c, i)?;
        until(c, i, "?>").map(|_| ())
    }
    fn external_id(&mut self, c: &[char], i: &mut usize) -> R<bool> {
        if at(c, *i, "SYSTEM") {
            *i += 6;
            need_ws(c, i)?;
            quoted(c, i)?;
            Ok(true)
        } else if at(c, *i, "PUBLIC") {
            *i += 6;
            need_ws(c, i)?;
            quoted(c, i)?;
            need_ws(c, i)?;
            quoted(c, i)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn doctype(&mut self, c: &[char], i: &mut usize) -> R<()> {
        *i += 9;
        need_ws(c, i)?;
        name(c, i)?;
        let ws = skip_ws(c, i);
        if ws && self.external_id(c, i)? {
            self.ext_subset = true;
            skip_ws(c, i);
        }
        if c.get(*i) == Some(&'[') {
            *i += 1;
            loop {
                skip_ws(c, i);
                if *i >= c.len() {
                    return Err(());
                }
                if c[*i] == ']' {
                    *i += 1;
                    break;
                } else if at(c, *i, "<!ENTITY") {
                    self.entity_decl(c, i)?;
                } else if at(c, *i, "<!--") {
                    self.comment(c, i)?;
                } else if at(c, *i, "<?") {
                    self.pi(c, i)?;
                } else if at(c, *i, "<!") {
                    // ELEMENT, ATTLIST, NOTATION: bis zum '>' (Text in Anführungszeichen überspringen)
                    *i += 2;
                    loop {
                        match c.get(*i) {
                            None => return Err(()),
                            Some('>') => {
                                *i += 1;
                                break;
                            }
                            Some('"') | Some('\'') => {
                                quoted(c, i)?;
                            }
                            _ => *i += 1,
                        }
                    }
                } else if c[*i] == '%' {
                    *i += 1;
                    name(c, i)?;
                    expect(c, i, ";")?;
                } else {
                    return Err(());
                }
            }
            skip_ws(c, i);
        }
        expect(c, i, ">")
    }
    fn entity_decl(&mut self, c: &[char], i: &mut usize) -> R<()> {
        *i += 8;
        need_ws(c, i)?;
        let pe = c.get(*i) == Some(&'%');
        if pe {
            *i += 1;
            need_ws(c, i)?;
        }
        let n = name(c, i)?;
        need_ws(c, i)?;
        let ent = if matches!(c.get(*i), Some('"') | Some('\'')) {
            let raw = quoted(c, i)?;
            let mut v = Vec::with_capacity(raw.len());
            let mut k = 0;
            while k < raw.len() {
                match raw[k] {
                    '&' if raw.get(k + 1) == Some(&'#') => {
                        k += 1;
                        v.push(char_ref(&raw, &mut k)?);
                    }
                    '&' => {
                        // allgemeine Entität: bleibt als Text, erst beim Einsetzen aufgelöst
                        let s = k;
                        k += 1;
                        name(&raw, &mut k)?;
                        expect(&raw, &mut k, ";")?;
                        v.extend_from_slice(&raw[s..k]);
                    }
                    '%' => return Err(()),
                    ch => {
                        v.push(ch);
                        k += 1;
                    }
                }
            }
            Ent::Int(v)
        } else {
            if !self.external_id(c, i)? {
                return Err(());
            }
            let ws = skip_ws(c, i);
            if ws && at(c, *i, "NDATA") {
                *i += 5;
                need_ws(c, i)?;
                name(c, i)?;
            }
            Ent::Ext
        };
        skip_ws(c, i);
        expect(c, i, ">")?;
        if !pe && !self.ents.contains_key(&n) {
            self.ents.insert(n, ent);
        }
        Ok(())
    }
    fn lookup(&self, p: &str) -> Option<&str> {
        if p == "xml" {
            return Some(XML_NS);
        }
        self.ns.iter().rev().find(|(q, _)| q == p).map(|(_, u)| u.as_str())
    }
    /// Text einer Eigenschaft in `out` (Leerzeichen-Zeichen werden Leerzeichen, Entitäten aufgelöst)
    fn att_text(&mut self, src: &[char], out: &mut String) -> R<()> {
        let mut k = 0;
        while k < src.len() {
            match src[k] {
                '<' => return Err(()),
                '&' => {
                    k += 1;
                    self.att_ref(src, &mut k, out)?;
                }
                '\t' | '\n' | '\r' => {
                    out.push(' ');
                    k += 1;
                }
                ch => {
                    out.push(ch);
                    k += 1;
                }
            }
        }
        Ok(())
    }
    fn att_ref(&mut self, c: &[char], i: &mut usize, out: &mut String) -> R<()> {
        if c.get(*i) == Some(&'#') {
            out.push(char_ref(c, i)?);
            return Ok(());
        }
        let n = name(c, i)?;
        expect(c, i, ";")?;
        if let Some(ch) = predefined(&n) {
            out.push(ch);
            return Ok(());
        }
        let v = match self.ents.get(&n) {
            Some(Ent::Int(v)) => v.clone(),
            Some(Ent::Ext) => return Err(()),
            None if self.ext_subset => return Ok(()),
            None => return Err(()),
        };
        if self.open.contains(&n) {
            return Ok(()); // ruft sich selbst auf: leer (wie der Browser)
        }
        if self.open.len() >= MAX_ENT_DEPTH {
            return Err(());
        }
        self.expanded += v.len();
        if self.expanded > MAX_EXPAND {
            return Err(());
        }
        self.open.push(n);
        let r = self.att_text(&v, out);
        self.open.pop();
        r
    }
    /// Start-Tag ab '<': neues Element, ob es gleich endet (/>) und die Marke für die Kürzel
    fn start_tag(&mut self, c: &[char], i: &mut usize) -> R<(usize, bool, usize)> {
        *i += 1;
        let qname = name(c, i)?;
        let mut attrs: Vec<(String, String)> = vec![];
        let empty;
        loop {
            let ws = skip_ws(c, i);
            if at(c, *i, ">") {
                *i += 1;
                empty = false;
                break;
            }
            if at(c, *i, "/>") {
                *i += 2;
                empty = true;
                break;
            }
            if !ws {
                return Err(());
            }
            let an = name(c, i)?;
            skip_ws(c, i);
            expect(c, i, "=")?;
            skip_ws(c, i);
            let raw = quoted(c, i)?;
            let mut v = String::new();
            self.att_text(&raw, &mut v)?;
            if attrs.iter().any(|(k, _)| *k == an) {
                return Err(());
            }
            attrs.push((an, v));
        }
        let mark = self.ns.len();
        for (k, v) in &attrs {
            if k == "xmlns" {
                self.ns.push((String::new(), v.clone()));
            } else if let Some(p) = k.strip_prefix("xmlns:") {
                if p.is_empty() || p.contains(':') || v.is_empty() || p == "xmlns" || (p == "xml") != (v == XML_NS) {
                    return Err(());
                }
                if p != "xml" {
                    self.ns.push((p.to_string(), v.clone()));
                }
            }
        }
        let (pre, local) = split_q(&qname)?;
        if let Some(p) = pre {
            if p == "xmlns" || self.lookup(p).is_none() {
                return Err(());
            }
        }
        let mut seen: Vec<(String, String)> = vec![];
        for (k, _) in &attrs {
            if k == "xmlns" || k.starts_with("xmlns:") {
                continue;
            }
            if let (Some(p), l) = split_q(k)? {
                let u = self.lookup(p).ok_or(())?.to_string();
                if seen.iter().any(|(su, sl)| *su == u && sl == l) {
                    return Err(());
                }
                seen.push((u, l.to_string()));
            }
        }
        let tag = local.to_lowercase();
        self.els.push(El {
            qname,
            tag,
            attrs,
            kids: vec![],
            css: String::new(),
        });
        Ok((self.els.len() - 1, empty, mark))
    }
    /// Text-Speicher, wenn wir gerade in einem <style> sind
    fn css_of(&mut self, stack: &[(usize, usize)]) -> Option<&mut String> {
        let e = self.els.get_mut(stack.last()?.0)?;
        (e.tag == "style").then_some(&mut e.css)
    }
    /// Inhalt: bis das Element unten im Stapel geschlossen ist (Datei) oder bis zum Ende (Text einer Entität)
    fn content(&mut self, c: &[char], i: &mut usize, stack: &mut Vec<(usize, usize)>, entity: bool) -> R<()> {
        let base = stack.len();
        loop {
            if !entity && stack.is_empty() {
                return Ok(());
            }
            if *i >= c.len() {
                return if entity && stack.len() == base { Ok(()) } else { Err(()) };
            }
            if c[*i] == '<' {
                if at(c, *i, "</") {
                    *i += 2;
                    let n = name(c, i)?;
                    skip_ws(c, i);
                    expect(c, i, ">")?;
                    if entity && stack.len() <= base {
                        return Err(());
                    }
                    let (top, mark) = stack.pop().ok_or(())?;
                    if self.els[top].qname != n {
                        return Err(());
                    }
                    self.ns.truncate(mark);
                } else if at(c, *i, "<!--") {
                    self.comment(c, i)?;
                } else if at(c, *i, "<![CDATA[") {
                    *i += 9;
                    let a = *i;
                    let e = until(c, i, "]]>")?;
                    if let Some(css) = self.css_of(stack) {
                        css.extend(&c[a..e]);
                    }
                } else if at(c, *i, "<?") {
                    self.pi(c, i)?;
                } else if at(c, *i, "<!") {
                    return Err(());
                } else {
                    let parent = stack.last().ok_or(())?.0;
                    let (el, empty, mark) = self.start_tag(c, i)?;
                    self.els[parent].kids.push(el);
                    if empty {
                        self.ns.truncate(mark);
                    } else {
                        stack.push((el, mark));
                    }
                }
            } else if c[*i] == '&' {
                *i += 1;
                if c.get(*i) == Some(&'#') {
                    let ch = char_ref(c, i)?;
                    if let Some(css) = self.css_of(stack) {
                        css.push(ch);
                    }
                    continue;
                }
                let n = name(c, i)?;
                expect(c, i, ";")?;
                if let Some(ch) = predefined(&n) {
                    if let Some(css) = self.css_of(stack) {
                        css.push(ch);
                    }
                    continue;
                }
                let v = match self.ents.get(&n) {
                    Some(Ent::Int(v)) => v.clone(),
                    Some(Ent::Ext) => continue,
                    None if self.ext_subset => continue,
                    None => return Err(()),
                };
                if self.open.contains(&n) {
                    continue;
                }
                if self.open.len() >= MAX_ENT_DEPTH {
                    return Err(());
                }
                self.expanded += v.len();
                if self.expanded > MAX_EXPAND {
                    return Err(());
                }
                self.open.push(n);
                let mut k = 0;
                let r = self.content(&v, &mut k, stack, true);
                self.open.pop();
                r?;
            } else {
                if at(c, *i, "]]>") {
                    return Err(());
                }
                if let Some(css) = self.css_of(stack) {
                    css.push(c[*i]);
                }
                *i += 1;
            }
        }
    }
}

/// XML lesen: alle Elemente (Index 0 = Wurzel) oder None, wenn die Datei kein wohlgeformtes XML ist
pub fn parse_xml(text: &str) -> Option<Vec<El>> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut c: Vec<char> = Vec::with_capacity(t.len());
    let mut it = t.chars().peekable();
    while let Some(ch) = it.next() {
        if ch == '\r' {
            if it.peek() == Some(&'\n') {
                it.next();
            }
            c.push('\n');
        } else {
            c.push(ch);
        }
    }
    if c.iter().any(|ch| !is_char(*ch)) {
        return None;
    }
    let mut x = Xml {
        els: vec![],
        ents: HashMap::new(),
        ext_subset: false,
        ns: vec![],
        expanded: 0,
        open: vec![],
    };
    let mut i = 0usize;
    let r: R<()> = (|| {
        if at(&c, 0, "<?xml") && c.get(5).is_some_and(|ch| is_ws(*ch)) {
            i = 5;
            until(&c, &mut i, "?>")?;
        }
        let mut dt = true;
        let misc = |x: &mut Xml, i: &mut usize, dt: &mut bool| -> R<()> {
            loop {
                skip_ws(&c, i);
                if at(&c, *i, "<!--") {
                    x.comment(&c, i)?;
                } else if at(&c, *i, "<?") {
                    x.pi(&c, i)?;
                } else if *dt && at(&c, *i, "<!DOCTYPE") {
                    x.doctype(&c, i)?;
                    *dt = false;
                } else {
                    return Ok(());
                }
            }
        };
        misc(&mut x, &mut i, &mut dt)?;
        if c.get(i) != Some(&'<') {
            return Err(());
        }
        let (root, empty, mark) = x.start_tag(&c, &mut i)?;
        if !empty {
            let mut stack = vec![(root, mark)];
            x.content(&c, &mut i, &mut stack, false)?;
        }
        dt = false;
        misc(&mut x, &mut i, &mut dt)?;
        if i != c.len() {
            return Err(());
        }
        Ok(())
    })();
    r.ok().map(|_| x.els)
}

// ===================================================================== SVG

type Mat = [f64; 6];
const PX: f64 = 25.4 / 96.0;
/// Höchstens so viele Elemente (mit allen <use>-Kopien) – echte Zeichnungen bleiben weit darunter
const MAX_VISITS: u32 = 300_000;
const SKIP: [&str; 14] = [
    "defs",
    "clippath",
    "mask",
    "symbol",
    "metadata",
    "title",
    "desc",
    "style",
    "script",
    "marker",
    "pattern",
    "lineargradient",
    "radialgradient",
    "filter",
];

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
fn apply(m: &Mat, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}
const IDENTITY: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
fn inverse(m: &Mat) -> Option<Mat> {
    let d = m[0] * m[3] - m[1] * m[2];
    (d.is_finite() && d != 0.0).then(|| [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d, (m[2] * m[5] - m[3] * m[4]) / d, (m[1] * m[4] - m[0] * m[5]) / d])
}
fn translate(tx: f64, ty: f64) -> Mat {
    [1.0, 0.0, 0.0, 1.0, tx, ty]
}
/// matScaleFactor: `Math.sqrt(|det|) || 1`
fn scale_factor(m: &Mat) -> f64 {
    let v = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
    if v == 0.0 || v.is_nan() {
        1.0
    } else {
        v
    }
}
fn is_uniform(m: &Mat) -> bool {
    let (sx, sy) = (hypot2(m[0], m[1]), hypot2(m[2], m[3]));
    let dot = m[0] * m[2] + m[1] * m[3];
    (sx - sy).abs() < 1e-6 * mx(sx, sy) && dot.abs() < 1e-6 * sx * sy
}
fn truthy(v: Option<f64>) -> bool {
    matches!(v, Some(x) if x != 0.0 && !x.is_nan())
}
/// UNIT_MM[...] (in JavaScript ein Objekt: "constructor" gibt dort keine Zahl)
fn unit_mm(u: &str) -> Option<f64> {
    Some(match u {
        "mm" => 1.0,
        "cm" => 10.0,
        "in" => 25.4,
        "pt" => 25.4 / 72.0,
        "pc" => 25.4 / 6.0,
        "px" | "" => PX,
        "q" => 0.25,
        "constructor" => f64::NAN,
        _ => return None,
    })
}
/// lengthToMm: `/^([-+]?[\d.]+(?:e[-+]?\d+)?)\s*([a-z%]*)$/i`
fn length_to_mm(v: Option<&str>) -> Option<f64> {
    let v = v.filter(|s| !s.is_empty())?;
    let c: Vec<char> = v.trim_matches(js_space).chars().collect();
    let mut j = usize::from(matches!(c.first(), Some('-') | Some('+')));
    let s = j;
    while j < c.len() && (c[j].is_ascii_digit() || c[j] == '.') {
        j += 1;
    }
    if j == s {
        return None;
    }
    if matches!(c.get(j), Some('e') | Some('E')) {
        let mut k = j + 1 + usize::from(matches!(c.get(j + 1), Some('-') | Some('+')));
        let ds = k;
        while k < c.len() && c[k].is_ascii_digit() {
            k += 1;
        }
        if k > ds {
            j = k;
        }
    }
    let num: String = c[..j].iter().collect();
    while j < c.len() && js_space(c[j]) {
        j += 1;
    }
    let us = j;
    while j < c.len() && (c[j].is_ascii_alphabetic() || c[j] == '%') {
        j += 1;
    }
    if j != c.len() {
        return None;
    }
    let unit: String = c[us..].iter().collect();
    if unit == "%" {
        return None;
    }
    unit_mm(&unit.to_ascii_lowercase()).map(|f| parse_float(&num) * f)
}
/// Zahl einer Eigenschaft in Benutzer-Einheiten ("10mm" wird umgerechnet), sonst parseFloat oder 0
fn num(el: &El, a: &str) -> f64 {
    let v = match el.get(a) {
        Some(v) if !v.is_empty() => v,
        _ => return 0.0,
    };
    let mm = length_to_mm(Some(v));
    let n = parse_float(v);
    if v.trim_matches(js_space).chars().last().is_some_and(|c| c.is_ascii_alphabetic()) {
        if let Some(mm) = mm {
            return mm / PX;
        }
    }
    if n.is_finite() {
        n
    } else {
        0.0
    }
}
/// Länge in Benutzer-Einheiten; Prozent von `base` (unbekannt: None), ohne Angabe None
fn len_of(el: &El, a: &str, base: Option<f64>) -> Option<f64> {
    let v = el.get(a)?.trim_matches(js_space);
    match v.strip_suffix('%') {
        Some(p) => Some(parse_float(p) / 100.0 * base?).filter(|v| v.is_finite()),
        None if v.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) => Some(num(el, a)),
        None => None,
    }
}
/// was aus <style> zählt
const PROPS: [&str; 8] = ["display", "visibility", "fill", "fill-rule", "stroke", "clip-path", "clip-rule", "overflow"];
/// Einfache Auswahl aus einem <style>-Block: Element, #Kennung, Klassen – nur für die Eigenschaften in `PROPS`
struct Rule {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    /// was gewinnt: !important, Kennungen, Klassen, Element (bei Gleichstand die spätere Regel)
    weight: [usize; 4],
    value: String,
}
type Rules = HashMap<&'static str, Vec<Rule>>;
/// mehr Regeln je Eigenschaft hat keine echte Datei
const MAX_RULES: usize = 2000;

/// `display:none; visibility : hidden` → Wert der Eigenschaft (der letzte gilt), klein und ohne Leerzeichen, und ob !important
fn declared(style: &str, prop: &str) -> Option<(String, bool)> {
    // Kennungen wie url(#Maske) unterscheiden Groß und Klein
    let clean = |t: &str| {
        let t: String = t.chars().filter(|c| !js_space(*c)).collect();
        if t.contains('#') { t } else { t.to_lowercase() }
    };
    let mut found: Option<(String, bool)> = None;
    for (k, v) in style.split(';').filter_map(|d| d.split_once(':')) {
        if clean(k) != prop {
            continue;
        }
        let v = clean(v);
        let (v, strong) = match v.strip_suffix("!important") {
            Some(w) => (w.to_string(), true),
            None => (v, false),
        };
        if strong || !found.as_ref().is_some_and(|f| f.1) {
            found = Some((v, strong));
        }
    }
    found
}
/// `.st0`, `path.st0`, `#a`, `g`, `*`: None bei allem anderen (Leerzeichen, >, :, [ …)
fn selector(s: &str) -> Option<(Option<String>, Option<String>, Vec<String>)> {
    let s = s.trim();
    let word = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_' || !c.is_ascii());
    let cut = s.find(['.', '#']).unwrap_or(s.len());
    let (tag, mut rest) = s.split_at(cut);
    let (mut id, mut classes) = (None, vec![]);
    while !rest.is_empty() {
        let end = rest[1..].find(['.', '#']).map_or(rest.len(), |e| e + 1);
        let (one, more) = rest.split_at(end);
        if !word(&one[1..]) {
            return None;
        }
        if one.starts_with('#') { id = Some(one[1..].to_string()) } else { classes.push(one[1..].to_string()) }
        rest = more;
    }
    if !(tag == "*" || word(tag) || (tag.is_empty() && cut < s.len())) {
        return None;
    }
    Some(((!tag.is_empty() && tag != "*").then(|| tag.to_lowercase()), id, classes))
}
/// Regeln, die etwas ein- oder ausblenden; @media und Ähnliches bleibt weg
fn css_rules(css: &str) -> Rules {
    let mut text = String::new();
    let mut left = css;
    while let Some(a) = left.find("/*") {
        text.push_str(&left[..a]);
        text.push(' ');
        left = left[a + 2..].find("*/").map_or("", |e| &left[a + 2 + e + 2..]);
    }
    text.push_str(left);
    let text = text.replace("<!--", " ").replace("-->", " ");
    let mut out: Rules = HashMap::new();
    let mut rest = text.as_str();
    while let Some(open) = rest.find('{') {
        // Anweisungen ohne Block davor (@import …;)
        let head = rest[..open].rsplit(';').next().unwrap_or("").trim();
        let inner = &rest[open + 1..];
        let mut depth = 1;
        let end = inner.find(|c: char| {
            depth += i32::from(c == '{') - i32::from(c == '}');
            depth == 0
        });
        let body = &inner[..end.unwrap_or(inner.len())];
        rest = end.map_or("", |e| &inner[e + 1..]);
        if head.starts_with('@') {
            continue;
        }
        let set: Vec<(&'static str, String, bool)> = PROPS.iter().filter_map(|p| declared(body, p).map(|(v, strong)| (*p, v, strong))).collect();
        if set.is_empty() {
            continue;
        }
        for (tag, id, classes) in head.split(',').filter_map(selector) {
            for (p, value, strong) in &set {
                let list = out.entry(p).or_default();
                if list.len() < MAX_RULES {
                    let weight = [usize::from(*strong), usize::from(id.is_some()), classes.len(), usize::from(tag.is_some())];
                    list.push(Rule { tag: tag.clone(), id: id.clone(), classes: classes.clone(), weight, value: value.clone() });
                }
            }
        }
    }
    out
}
/// Wert einer Eigenschaft. Es gilt: style="…" vor <style> vor der Eigenschaft
fn value(el: &El, rules: &Rules, prop: &str) -> Option<String> {
    let class = el.get("class").unwrap_or("");
    let own = declared(el.get("style").unwrap_or(""), prop);
    let hit = |r: &&Rule| r.tag.as_ref().is_none_or(|t| *t == el.tag) && r.id.as_deref().is_none_or(|i| el.get("id") == Some(i)) && r.classes.iter().all(|c| class.split(js_space).any(|k| k == c));
    // bei gleichem Gewicht nimmt max_by_key das letzte
    let sheet = rules.get(prop).and_then(|l| l.iter().filter(hit).max_by_key(|r| r.weight));
    match (own, sheet) {
        (Some((_, false)), Some(r)) if r.weight[0] == 1 => Some(r.value.clone()),
        (Some((v, _)), _) => Some(v),
        (None, Some(r)) => Some(r.value.clone()),
        (None, None) => el.get(prop).map(str::to_string),
    }
}
fn is_hidden(el: &El, rules: &Rules) -> bool {
    value(el, rules, "display").as_deref() == Some("none") || value(el, rules, "visibility").as_deref() == Some("hidden")
}
/// `url(#a)`, auch mit Anführungszeichen → Kennung
fn url_id(v: &str) -> Option<&str> {
    let v = v.trim();
    let inner = v.get(..4).filter(|h| h.eq_ignore_ascii_case("url(")).and(v.get(4..))?.split(')').next()?;
    inner.trim().trim_matches(['"', '\'']).trim().strip_prefix('#')
}
/// transform wie früher über JSON: was keine endliche Zahl ist, wird NaN
fn transform_of(t: &str) -> Mat {
    parse_transform(t).map(|v| if v.is_finite() { v } else { f64::NAN })
}

pub struct Shape {
    pub pts: Vec<(f64, f64)>,
    pub closed: bool,
    pub key: Option<String>,
    pub layer: Option<String>,
}
pub struct Circle {
    pub c: [f64; 3],
    pub key: Option<String>,
    pub layer: Option<String>,
}
pub struct Doc {
    pub paths: Vec<Shape>,
    pub circles: Vec<Circle>,
    pub skipped_path: u32,
    pub skipped_text: u32,
    pub skipped_image: u32,
    /// Formen, die eine Schnittmaske (clip-path) oder der Rand einer eingebetteten Zeichnung ganz oder zum Teil verdeckt
    pub clipped: u32,
    pub w_mm: Option<f64>,
    pub h_mm: Option<f64>,
}

/// wie gemalt wird, vererbt von den Gruppen darüber – nur gefragt, wenn es Masken gibt
#[derive(Clone, Copy)]
struct Look {
    fill: bool,
    even_odd: bool,
    stroke: bool,
    /// innerhalb eines <clipPath>: dort zählt `clip-rule`
    mask: bool,
}

struct Walk<'a> {
    els: &'a [El],
    rules: Rules,
    /// Die Datei hat Schnittmasken oder Zeichnungen in der Zeichnung
    masks: bool,
    clip: Clip,
    look: Look,
    /// Breite und Höhe, auf die sich Prozente beziehen
    view: Option<(f64, f64)>,
    /// so viele Schnittmasken ineinander werden gerade gelesen
    nested: u32,
    /// Maße eines Elements werden gesucht: dabei zählen Masken nicht
    bare: bool,
    /// gelesene Masken: Element und Matrix
    seen: HashMap<(usize, [u64; 6]), MaskRings>,
    ids: HashMap<&'a str, usize>,
    visits: u32,
    too_big: bool,
    key: Option<String>,
    layer: Option<String>,
    sub: u32,
    out: Doc,
}

type MaskRings = Rc<(Vec<Vec<Pt>>, bool)>;

impl Walk<'_> {
    fn from(&self) -> (Option<String>, Option<String>) {
        (
            self.key
                .as_ref()
                .map(|k| if self.sub > 0 { format!("{k}#{}", self.sub) } else { k.clone() }),
            self.layer.clone(),
        )
    }
    fn walk(&mut self, e: usize, m: &Mat, depth: u32, use_: Option<&str>, layer: &str) {
        if depth > 50 || self.too_big {
            return;
        }
        self.visits += 1;
        if self.visits > MAX_VISITS {
            self.too_big = true;
            return;
        }
        let els = self.els;
        let el = &els[e];
        let tag = el.tag.as_str();
        if SKIP.contains(&tag) || is_hidden(el, &self.rules) {
            return;
        }
        let mm = match el.get("transform") {
            Some(t) if !t.is_empty() => mat_mul(m, &transform_of(t)),
            _ => *m,
        };
        if self.masks {
            let old = (self.clip.clone(), self.look, self.view);
            self.style(e, &mm);
            self.draw(e, &mm, depth, use_, layer);
            (self.clip, self.look, self.view) = old;
        } else {
            self.draw(e, &mm, depth, use_, layer);
        }
    }
    /// Füllung und Masken dieses Elements
    fn style(&mut self, e: usize, m: &Mat) {
        let el = &self.els[e];
        let get = |p: &str| value(el, &self.rules, p).filter(|v| v != "inherit");
        let seen = |v: String| v != "none" && v != "transparent";
        let rule = get(if self.look.mask { "clip-rule" } else { "fill-rule" });
        let (fill, stroke, mask) = (get("fill").map(seen), get("stroke").map(seen), get("clip-path"));
        self.look.fill = fill.unwrap_or(self.look.fill);
        self.look.stroke = stroke.unwrap_or(self.look.stroke);
        self.look.even_odd = rule.map_or(self.look.even_odd, |r| r == "evenodd");
        if self.bare {
            return;
        }
        if let Some(c) = mask.as_deref().and_then(url_id).and_then(|id| self.ids.get(id)).copied().filter(|c| self.els[*c].tag == "clippath") {
            if let Some(r) = self.mask_of(c, e, m) {
                self.clip = self.clip.and(&r.0, r.1);
            }
        }
    }
    /// alles in diesen Elementen für sich lesen, ohne die Masken von außen
    fn aside(&mut self, list: &[usize], m: &Mat, mask: bool) -> Vec<(Vec<Vec<Pt>>, bool)> {
        let empty = Doc { paths: vec![], circles: vec![], skipped_path: 0, skipped_text: 0, skipped_image: 0, clipped: 0, w_mm: None, h_mm: None };
        let out = std::mem::replace(&mut self.out, empty);
        let clip = std::mem::take(&mut self.clip);
        let old = (self.look, self.key.take(), self.layer.take(), self.sub, self.view);
        let mut found = vec![];
        for &k in list {
            self.look = Look { fill: true, even_odd: false, stroke: false, mask };
            let rule = value(&self.els[k], &self.rules, "clip-rule").is_some_and(|r| r == "evenodd");
            self.walk(k, m, 5, None, "");
            let circles = std::mem::take(&mut self.out.circles).into_iter().map(|c| ring_of(c.c[0], c.c[1], c.c[2], c.c[2], &IDENTITY));
            let paths = std::mem::take(&mut self.out.paths).into_iter().map(|p| p.pts);
            let rings: Vec<Vec<Pt>> = paths.chain(circles).map(|r| r.into_iter().map(|(x, y)| Pt { x, y }).collect()).collect();
            found.push((rings, rule));
        }
        // Text als Maske kann das hier nicht lesen: lieber alles zeigen als alles verdecken
        if self.out.skipped_text > 0 {
            found.clear();
        }
        (self.look, self.key, self.layer, self.sub, self.view) = old;
        (self.out, self.clip) = (out, clip);
        found
    }
    /// Ringe einer Maske in mm; None = nicht zu lesen
    fn mask_of(&mut self, c: usize, e: usize, m: &Mat) -> Option<MaskRings> {
        if self.nested > 3 {
            return None;
        }
        self.nested += 1;
        let r = self.read_mask(c, e, m);
        self.nested -= 1;
        r
    }
    fn read_mask(&mut self, c: usize, e: usize, m: &Mat) -> Option<MaskRings> {
        let el = &self.els[c];
        let by_box = el.get("clipPathUnits") == Some("objectBoundingBox");
        let key = (c, m.map(f64::to_bits));
        if let Some(r) = self.seen.get(&key).filter(|_| !by_box) {
            return Some(r.clone());
        }
        let mut cm = *m;
        if by_box {
            // Maße der Maske als Anteil am Element
            let me = &self.els[e];
            let own: Vec<usize> = if ["g", "a", "svg", "switch"].contains(&me.tag.as_str()) { me.kids.clone() } else { vec![e] };
            // das Element selbst ohne seine Verschiebung: sie steckt schon in `m`
            let back = if own == [e] { me.get("transform").filter(|t| !t.is_empty()).and_then(|t| inverse(&transform_of(t))).unwrap_or(IDENTITY) } else { IDENTITY };
            let bare = std::mem::replace(&mut self.bare, true);
            let found = self.aside(&own, &back, false);
            self.bare = bare;
            let b = found.into_iter().flat_map(|l| l.0).flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [mn(b[0], q.x), mn(b[1], q.y), mx(b[2], q.x), mx(b[3], q.y)]);
            if !(b[2] > b[0] && b[3] > b[1]) {
                return None;
            }
            cm = mat_mul(&cm, &[b[2] - b[0], 0.0, 0.0, b[3] - b[1], b[0], b[1]]);
        }
        if let Some(t) = el.get("transform").filter(|t| !t.is_empty()) {
            cm = mat_mul(&cm, &transform_of(t));
        }
        let kids: Vec<usize> = el.kids.iter().copied().filter(|k| !SKIP.contains(&self.els[*k].tag.as_str())).collect();
        let list = self.aside(&kids, &cm, true);
        if list.is_empty() && !kids.is_empty() {
            return None;
        }
        let mut r = match list.as_slice() {
            [one] => one.clone(),
            _ => (importclip::join(&list), true),
        };
        // eine Maske kann selbst eine haben
        let own = value(&self.els[c], &self.rules, "clip-path");
        if let Some(o) = own.as_deref().and_then(url_id).and_then(|id| self.ids.get(id)).copied().filter(|o| *o != c && self.els[*o].tag == "clippath") {
            if let Some(o) = self.mask_of(o, e, m) {
                r = (Clip::default().and(&r.0, r.1).and(&o.0, o.1).outline(None), true);
            }
        }
        let r = Rc::new(r);
        if !by_box && self.seen.len() < 1000 {
            self.seen.insert(key, r.clone());
        }
        Some(r)
    }
    /// Zeichnung in der Zeichnung (<svg> in <svg>, <symbol> über <use>): Lage, eigene Einheiten (viewBox) und ihr Rand als Maske.
    /// `size` = Breite und Höhe am <use>. None = nicht zu sehen (Breite oder Höhe 0)
    fn inner(&mut self, e: usize, m: &Mat, size: Option<&El>) -> Option<Mat> {
        let el = &self.els[e];
        let base = |k: usize| self.view.map(|v| if k == 0 { v.0 } else { v.1 });
        let side = |a: &str, k: usize| size.and_then(|u| len_of(u, a, base(k))).or_else(|| len_of(el, a, base(k))).or(base(k));
        let (w, h) = (side("width", 0), side("height", 1));
        if w.is_some_and(|w| w <= 0.0) || h.is_some_and(|h| h <= 0.0) {
            return None;
        }
        let at = if el.tag == "svg" { (len_of(el, "x", base(0)).unwrap_or(0.0), len_of(el, "y", base(1)).unwrap_or(0.0)) } else { (0.0, 0.0) };
        let mut mm = mat_mul(m, &translate(at.0, at.1));
        let (Some(w), Some(h)) = (w, h) else { return Some(mm) };
        self.view = Some((w, h));
        if !value(el, &self.rules, "overflow").is_some_and(|v| v == "visible" || v == "auto") {
            let ring = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|p| apply(&mm, p.0, p.1)).map(|(x, y)| Pt { x, y }).to_vec();
            self.clip = self.clip.and(&[ring], false);
        }
        let vb = js_split(el.get("viewBox").unwrap_or(""));
        if vb.len() == 4 && vb.iter().all(|v| v.is_finite()) && vb[2] > 0.0 && vb[3] > 0.0 {
            let (mut sx, mut sy) = (w / vb[2], h / vb[3]);
            let (mut tx, mut ty) = (0.0, 0.0);
            let (ax, ay, slice) = fit(el.get("preserveAspectRatio").unwrap_or(""));
            if let Some((ax, ay)) = ax.zip(ay) {
                let s = if slice { mx(sx, sy) } else { mn(sx, sy) };
                (tx, ty) = ((sx - s) * vb[2] * ax, (sy - s) * vb[3] * ay);
                (sx, sy) = (s, s);
            }
            mm = mat_mul(&mm, &mat_mul(&[sx, 0.0, 0.0, sy, tx, ty], &translate(-vb[0], -vb[1])));
            self.view = Some((vb[2], vb[3]));
        }
        Some(mm)
    }
    fn draw(&mut self, e: usize, mm: &Mat, depth: u32, use_: Option<&str>, layer: &str) {
        let els = self.els;
        let el = &els[e];
        let (tag, mm) = (el.tag.as_str(), *mm);
        let id = el.get("id").unwrap_or("");
        let mut layer = layer.to_string();
        if tag == "g" && el.get("inkscape:groupmode") == Some("layer") {
            layer = el.get("inkscape:label").filter(|s| !s.is_empty()).unwrap_or(id).to_string();
        }
        self.key = match use_ {
            Some(u) if !id.is_empty() => Some(format!("{u}{id}")),
            _ => None,
        };
        self.layer = if layer.is_empty() { None } else { Some(layer.clone()) };
        self.sub = 0;
        match tag {
            "svg" if e > 0 => {
                if let Some(mm) = self.inner(e, &mm, None) {
                    for &k in &el.kids {
                        self.walk(k, &mm, depth + 1, use_, &layer);
                    }
                }
            }
            "svg" | "g" | "a" | "switch" => {
                for &k in &el.kids {
                    self.walk(k, &mm, depth + 1, use_, &layer);
                }
            }
            "use" => {
                let href = el.get("href").filter(|s| !s.is_empty()).or(el.get("xlink:href")).unwrap_or("");
                let Some(&r) = self.ids.get(href.strip_prefix('#').unwrap_or(href)) else {
                    return;
                };
                let um = mat_mul(&mm, &translate(num(el, "x"), num(el, "y")));
                let inner = match use_ {
                    Some(u) if !id.is_empty() => Some(format!("{u}{id}/")),
                    _ => None,
                };
                if els[r].tag == "symbol" || (els[r].tag == "svg" && r > 0) {
                    // Breite und Höhe am <use> gelten für die Zeichnung darin
                    if let Some(um) = self.inner(r, &um, Some(el)) {
                        for &k in &els[r].kids {
                            self.walk(k, &um, depth + 1, inner.as_deref(), &layer);
                        }
                    }
                } else {
                    self.walk(r, &um, depth + 1, inner.as_deref(), &layer);
                }
            }
            "path" => self.path_data(el.get("d").unwrap_or(""), &mm),
            "rect" => self.rect(el, &mm),
            "circle" => {
                let r = num(el, "r");
                if r > 0.0 {
                    self.ellipse(num(el, "cx"), num(el, "cy"), r, r, &mm);
                }
            }
            "ellipse" => {
                let (rx, ry) = (num(el, "rx"), num(el, "ry"));
                if rx > 0.0 && ry > 0.0 {
                    self.ellipse(num(el, "cx"), num(el, "cy"), rx, ry, &mm);
                }
            }
            "line" => self.poly(vec![(num(el, "x1"), num(el, "y1")), (num(el, "x2"), num(el, "y2"))], false, &mm),
            "polyline" | "polygon" => {
                let v: Vec<f64> = js_split(el.get("points").unwrap_or(""))
                    .into_iter()
                    .filter(|v| v.is_finite())
                    .collect();
                let pts = v.chunks_exact(2).map(|p| (p[0], p[1])).collect();
                self.poly(pts, tag == "polygon", &mm);
            }
            "text" | "tspan" | "textpath" => self.out.skipped_text += 1,
            "image" => self.out.skipped_image += 1,
            _ => {
                for &k in &el.kids {
                    self.walk(k, &mm, depth + 1, use_, &layer);
                }
            }
        }
    }
    fn poly(&mut self, pts: Vec<(f64, f64)>, closed: bool, m: &Mat) {
        self.polys(vec![(pts, closed)], m);
    }
    /// alle Teile eines Elements: gefüllt gehören sie zusammen (Löcher)
    fn polys(&mut self, list: Vec<(Vec<(f64, f64)>, bool)>, m: &Mat) {
        let list = list.into_iter().filter(|p| p.0.len() > 1).map(|(p, closed)| (p.iter().map(|p| apply(m, p.0, p.1)).collect(), closed)).collect();
        for (pts, closed) in self.shown(list) {
            let (key, layer) = self.from();
            self.out.paths.push(Shape { pts, closed, key, layer });
            self.sub += 1;
        }
    }
    /// was die Masken davon zeigen (mm)
    fn shown(&mut self, list: Vec<(Vec<(f64, f64)>, bool)>) -> Vec<(Vec<(f64, f64)>, bool)> {
        if self.clip.is_none() {
            return list;
        }
        // offene Linien mit Strich bleiben Linien, auch wenn die Datei sie nebenbei füllt
        let (areas, lines): (Vec<_>, Vec<_>) = list.iter().partition(|p| self.look.fill && (p.1 || !self.look.stroke && p.0.len() > 2));
        let to = |l: &[&(Vec<(f64, f64)>, bool)]| l.iter().map(|p| (p.0.iter().map(|&(x, y)| Pt { x, y }).collect::<Vec<_>>(), p.1)).collect::<Vec<_>>();
        let (a, l) = (to(&areas), to(&lines));
        let (ca, cl) = (self.clip.cut(&a, Paint::Fill(self.look.even_odd)), self.clip.cut(&l, Paint::Line));
        if ca.is_none() && cl.is_none() {
            return list;
        }
        self.out.clipped += 1;
        ca.unwrap_or(a).into_iter().chain(cl.unwrap_or(l)).map(|(p, closed)| (p.iter().map(|p| (p.x, p.y)).collect(), closed)).collect()
    }
    fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, m: &Mat) {
        if rx == ry && is_uniform(m) {
            let (x, y) = apply(m, cx, cy);
            // eine Maske geht durch den Kreis: dann ist er keiner mehr
            let whole = self.clip.is_none() || {
                let ring: Vec<Pt> = ring_of(cx, cy, rx, ry, m).into_iter().map(|p| apply(m, p.0, p.1)).map(|(x, y)| Pt { x, y }).collect();
                self.clip.cut(&[(ring, true)], if self.look.fill { Paint::Fill(false) } else { Paint::Line }).is_none()
            };
            if whole {
                let (key, layer) = self.from();
                self.out.circles.push(Circle {
                    c: [x, y, rx * scale_factor(m)],
                    key,
                    layer,
                });
                return;
            }
        }
        self.poly(ring_of(cx, cy, rx, ry, m), true, m);
    }
    fn rect(&mut self, el: &El, m: &Mat) {
        let (x, y, w, h) = (num(el, "x"), num(el, "y"), num(el, "width"), num(el, "height"));
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let mut rx = if el.get("rx").is_some() { num(el, "rx") } else { f64::NAN };
        let mut ry = if el.get("ry").is_some() { num(el, "ry") } else { f64::NAN };
        if rx.is_nan() && !ry.is_nan() {
            rx = ry;
        }
        if ry.is_nan() && !rx.is_nan() {
            ry = rx;
        }
        rx = mn(if rx.is_nan() { 0.0 } else { rx }, w / 2.0);
        ry = mn(if ry.is_nan() { 0.0 } else { ry }, h / 2.0);
        if rx <= 0.0 || ry <= 0.0 {
            self.poly(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true, m);
            return;
        }
        let n = jsmath::js_num;
        let d = format!(
            "M{},{} H{} A{},{} 0 0 1 {},{} V{} A{},{} 0 0 1 {},{} H{} A{},{} 0 0 1 {},{} V{} A{},{} 0 0 1 {},{} Z",
            n(x + rx),
            n(y),
            n(x + w - rx),
            n(rx),
            n(ry),
            n(x + w),
            n(y + ry),
            n(y + h - ry),
            n(rx),
            n(ry),
            n(x + w - rx),
            n(y + h),
            n(x + rx),
            n(rx),
            n(ry),
            n(x),
            n(y + h - ry),
            n(y + ry),
            n(rx),
            n(ry),
            n(x + rx),
            n(y)
        );
        self.path_data(&d, m);
    }
    /// Pfad-Daten über importsvg.rs; ein Pfad mit nicht endlichen Punkten (kaputte Zahlen) wird übersprungen und gezählt
    fn path_data(&mut self, d: &str, m: &Mat) {
        let tol = CURVE_TOL / scale_factor(m);
        let subs = parse_path_data(d, tol);
        if subs.iter().any(|s| s.pts.iter().any(|p| !p.x.is_finite() || !p.y.is_finite())) {
            self.out.skipped_path += 1;
            return;
        }
        self.polys(subs.iter().map(|s| (s.pts.iter().map(|p| (p.x, p.y)).collect(), s.closed)).collect(), m);
    }
}

/// Punkte einer Ellipse, so fein, wie sie nach `m` sein muss
fn ring_of(cx: f64, cy: f64, rx: f64, ry: f64, m: &Mat) -> Vec<(f64, f64)> {
    let tol = CURVE_TOL / scale_factor(m);
    let n = mx(24.0, arc_segments(mx(rx, ry), PI * 2.0, tol));
    let mut pts = vec![];
    let mut i = 0.0;
    while i < n {
        let a = (i / n) * PI * 2.0;
        pts.push((cx + rx * jsmath::cos(a), cy + ry * jsmath::sin(a)));
        i += 1.0;
    }
    pts
}

/// preserveAspectRatio: Lage quer und hoch (0 Anfang, ½ Mitte, 1 Ende; None = verzerren) und ob „slice“ (füllen statt einpassen).
/// Ohne Angabe oder mit einer kaputten gilt „xMidYMid meet“
fn fit(v: &str) -> (Option<f64>, Option<f64>, bool) {
    let mut words = v.split_whitespace().skip_while(|w| *w == "defer");
    let align = words.next().unwrap_or("");
    if align == "none" {
        return (None, None, false);
    }
    let part = |p: &str| match p {
        "Min" => Some(0.0),
        "Mid" => Some(0.5),
        "Max" => Some(1.0),
        _ => None,
    };
    let at = |a: usize| align.get(a..a + 3).and_then(part);
    match (align.len() == 8 && align.starts_with('x') && align.get(4..5) == Some("Y")).then(|| at(1).zip(at(5))).flatten() {
        Some((x, y)) => (Some(x), Some(y), words.next() == Some("slice")),
        None => (Some(0.5), Some(0.5), false),
    }
}

/// Die ganze Datei lesen. Fehler: "invalid" (kein gültiges SVG) oder "tooBig" (zu viele Elemente mit allen <use>)
pub fn read(text: &str) -> Result<Doc, &'static str> {
    let els = parse_xml(text).ok_or("invalid")?;
    let svg = &els[0];
    if svg.qname.to_lowercase() != "svg" {
        return Err("invalid");
    }
    // ---- Einheiten: Benutzer-Einheit -> mm ----
    let vb = js_split(svg.get("viewBox").unwrap_or(""));
    let has_vb = vb.len() == 4 && vb.iter().all(|v| v.is_finite()) && vb[2] > 0.0 && vb[3] > 0.0;
    let w_mm = length_to_mm(svg.get("width"));
    let h_mm = length_to_mm(svg.get("height"));
    let (mut sx, mut sy, mut ox, mut oy) = (PX, PX, 0.0, 0.0);
    if has_vb {
        sx = if truthy(w_mm) { w_mm.unwrap_or(0.0) / vb[2] } else { PX };
        sy = if truthy(h_mm) {
            h_mm.unwrap_or(0.0) / vb[3]
        } else if truthy(w_mm) {
            sx
        } else {
            PX
        };
        ox = vb[0];
        oy = vb[1];
    }
    // Blatt und viewBox mit verschiedenen Seitenverhältnissen: nicht verzerren, sondern nach preserveAspectRatio einpassen.
    // Beim selben Verhältnis (bis auf gerundete Zahlen) bleibt es bei der Rechnung oben. Eine kaputte Länge („1.2.3mm“) misst nichts
    let (mut tx, mut ty) = (0.0, 0.0);
    let clean = |a: &str| svg.get(a).is_some_and(|v| v.matches('.').count() < 2);
    if has_vb && clean("width") && clean("height") && sx > 0.0 && sy > 0.0 && truthy(w_mm) && truthy(h_mm) && (sx / sy - 1.0).abs() > 1e-5 {
        let (ax, ay, slice) = fit(svg.get("preserveAspectRatio").unwrap_or(""));
        if let Some((ax, ay)) = ax.zip(ay) {
            let s = if slice { mx(sx, sy) } else { mn(sx, sy) };
            (tx, ty) = ((sx - s) * vb[2] * ax, (sy - s) * vb[3] * ay);
            (sx, sy) = (s, s);
        }
    }
    let doc_h = h_mm.unwrap_or(if has_vb { vb[3] * sy } else { 0.0 });
    // SVG: Y nach unten -> Maschine: Y nach oben. Dokument-Oberkante = doc_h
    let root = mat_mul(
        &[1.0, 0.0, 0.0, -1.0, 0.0, doc_h],
        &mat_mul(&[sx, 0.0, 0.0, sy, tx, ty], &translate(-ox, -oy)),
    );
    // querySelectorAll("[id]") unter der Wurzel, in Datei-Reihenfolge: das letzte gewinnt
    let mut ids = HashMap::new();
    let mut todo: Vec<usize> = svg.kids.iter().rev().copied().collect();
    while let Some(e) = todo.pop() {
        if let Some(id) = els[e].get("id") {
            ids.insert(id, e);
        }
        todo.extend(els[e].kids.iter().rev());
    }
    let css: Vec<&str> = els.iter().filter(|e| e.tag == "style").map(|e| e.css.as_str()).collect();
    let rules = css_rules(&css.join("\n"));
    let out = Doc {
        paths: vec![],
        circles: vec![],
        skipped_path: 0,
        skipped_text: 0,
        skipped_image: 0,
        clipped: 0,
        w_mm,
        h_mm,
    };
    let mut w = Walk {
        els: &els,
        rules,
        masks: els.iter().enumerate().any(|(i, e)| e.tag == "clippath" || e.tag == "symbol" || (i > 0 && e.tag == "svg")),
        clip: Clip::default(),
        look: Look { fill: true, even_odd: false, stroke: false, mask: false },
        view: if has_vb { Some((vb[2], vb[3])) } else { w_mm.zip(h_mm).map(|(w, h)| (w / PX, h / PX)).filter(|v| v.0 > 0.0 && v.1 > 0.0) },
        nested: 0,
        bare: false,
        seen: HashMap::new(),
        ids,
        visits: 0,
        too_big: false,
        key: None,
        layer: None,
        sub: 0,
        out,
    };
    w.walk(0, &root, 0, Some(""), "");
    if w.too_big {
        return Err("tooBig");
    }
    Ok(w.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// linke untere und rechte obere Ecke der ersten Form (mm)
    fn corners(head: &str) -> [f64; 4] {
        let d = read(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {head}><rect x="0" y="0" width="100" height="50"/></svg>"#)).unwrap();
        let p = &d.paths[0].pts;
        let r = |v: f64| (v * 1e6).round() / 1e6;
        p.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(r(q.0)), b[1].min(r(q.1)), b[2].max(r(q.0)), b[3].max(r(q.1))])
    }

    #[test]
    fn page_and_viewbox_with_other_proportions() {
        // Blatt 200 × 200, Zeichnung 100 × 50: passt mit dem Faktor 2 hinein, füllt es mit 4
        let at = |more: &str| corners(&format!(r#"width="200mm" height="200mm" viewBox="0 0 100 50" {more}"#));
        assert_eq!(at(""), [0.0, 50.0, 200.0, 150.0]);
        assert_eq!(at(r#"preserveAspectRatio="xMidYMid""#), [0.0, 50.0, 200.0, 150.0]);
        assert_eq!(at(r#"preserveAspectRatio="quatsch""#), [0.0, 50.0, 200.0, 150.0]);
        // Y zeigt in der Datei nach unten: YMin liegt oben am Blatt
        assert_eq!(at(r#"preserveAspectRatio="xMidYMin meet""#), [0.0, 100.0, 200.0, 200.0]);
        assert_eq!(at(r#"preserveAspectRatio="defer xMaxYMax""#), [0.0, 0.0, 200.0, 100.0]);
        assert_eq!(at(r#"preserveAspectRatio="none""#), [0.0, 0.0, 200.0, 200.0]);
        assert_eq!(at(r#"preserveAspectRatio="xMidYMid slice""#), [-100.0, 0.0, 300.0, 200.0]);
        assert_eq!(at(r#"preserveAspectRatio="xMinYMid slice""#), [0.0, 0.0, 400.0, 200.0]);
        assert_eq!(corners(r#"width="400mm" height="50mm" viewBox="0 0 100 50""#), [150.0, 0.0, 250.0, 50.0]);
        // gleiches Verhältnis oder nur eine Angabe: wie immer
        for h in [r#"width="100mm" height="50mm" viewBox="0 0 100 50""#, r#"width="100mm" viewBox="0 0 100 50""#, r#"width="100mm" height="50mm" viewBox="0 0 100 50" preserveAspectRatio="xMinYMin slice""#] {
            assert_eq!(corners(h), [0.0, 0.0, 100.0, 50.0], "{h}");
        }
    }

    /// Kästen aller Formen auf einem Blatt 100 × 100 mm (y nach unten wie in der Datei) und die Zahl der abgeschnittenen
    fn seen(inner: &str) -> (Vec<[i32; 4]>, u32) {
        let d = read(&format!(r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100mm" height="100mm" viewBox="0 0 100 100">{inner}</svg>"##)).unwrap();
        let r = |v: f64| v.round() as i32;
        let paths = d.paths.iter().map(|p| p.pts.iter().fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |b, q| [b[0].min(r(q.0)), b[1].min(r(100.0 - q.1)), b[2].max(r(q.0)), b[3].max(r(100.0 - q.1))]));
        let circles = d.circles.iter().map(|c| [r(c.c[0] - c.c[2]), r(100.0 - c.c[1] - c.c[2]), r(c.c[0] + c.c[2]), r(100.0 - c.c[1] + c.c[2])]);
        (paths.chain(circles).collect(), d.clipped)
    }

    #[test]
    fn drawings_in_the_drawing() {
        let sq = r#"<rect width="10" height="10"/>"#;
        // eigene Einheiten: 10 von 20 auf 40 mm, dazu Lage und Seitenverhältnis (mittig eingepasst)
        assert_eq!(seen(&format!(r#"<svg x="5" y="6" width="40" height="40" viewBox="0 0 20 20">{sq}</svg>{sq}"#)), (vec![[5, 6, 25, 26], [0, 0, 10, 10]], 0));
        assert_eq!(seen(&format!(r#"<svg width="80" height="40" viewBox="0 0 10 10">{sq}</svg>"#)).0, [[20, 0, 60, 40]]);
        assert_eq!(seen(&format!(r#"<svg width="80" height="40" viewBox="0 0 10 10" preserveAspectRatio="none">{sq}</svg>"#)).0, [[0, 0, 80, 40]]);
        // Prozente und ohne Angabe: das Blatt; ineinander
        assert_eq!(seen(&format!(r#"<svg x="10%" width="50%" height="50%" viewBox="0 0 10 10">{sq}</svg>"#)).0, [[10, 0, 60, 50]]);
        assert_eq!(seen(&format!(r#"<svg viewBox="0 0 50 50"><svg x="50%" width="25" height="25" viewBox="0 0 10 10">{sq}</svg></svg>"#)).0, [[50, 0, 100, 50]]);
        // der Rand schneidet ab, außer die Datei will es anders
        let wide = r#"<rect x="5" width="50" height="5"/>"#;
        assert_eq!(seen(&format!(r#"<svg width="20" height="20">{wide}</svg>"#)), (vec![[5, 0, 20, 5]], 1));
        assert_eq!(seen(&format!(r#"<svg width="20" height="20" overflow="visible">{wide}</svg>"#)), (vec![[5, 0, 55, 5]], 0));
        assert!(seen(&format!(r#"<svg width="0" height="20">{sq}</svg>"#)).0.is_empty());
        // Symbol: Breite und Höhe stehen am <use>
        let sym = format!(r#"<symbol id="a" viewBox="0 0 10 10">{sq}</symbol>"#);
        assert_eq!(seen(&format!(r##"{sym}<use href="#a" x="30" y="40" width="20" height="20"/><use xlink:href="#a" width="5" height="5"/>"##)).0, [[30, 40, 50, 60], [0, 0, 5, 5]]);
        assert_eq!(seen(&format!(r##"<symbol id="a">{sq}</symbol><use href="#a" x="30" y="40"/>"##)).0, [[30, 40, 40, 50]]);
    }

    #[test]
    fn masks() {
        let clip = |inner: &str, more: &str| format!(r#"<defs><clipPath id="Mk" {more}>{inner}</clipPath></defs>"#);
        let half = clip(r#"<rect width="20" height="100"/>"#, "");
        let wide = r#"<rect x="10" y="10" width="30" height="5"/>"#;
        let on = r##"clip-path="url(#Mk)""##;
        assert_eq!(seen(&format!("{half}<g {on}>{wide}</g>{wide}")), (vec![[10, 10, 20, 15], [10, 10, 40, 15]], 1));
        // an der Form selbst, mit style und aus einem Block; die Kennung unterscheidet Groß und Klein
        assert_eq!(seen(&format!(r##"{half}<rect style="clip-path: url('#Mk')" x="10" y="10" width="30" height="5"/>"##)).0, [[10, 10, 20, 15]]);
        assert_eq!(seen(&format!(r##"<style>.k{{clip-path:url(#Mk);fill:#FFF}}</style>{half}<g class="k">{wide}</g>"##)).0, [[10, 10, 20, 15]]);
        assert_eq!(seen(&format!(r##"{half}<g clip-path="url(#mk)">{wide}</g>"##)).0, [[10, 10, 40, 15]]);
        // Seitenrand als Maske: alles bleibt, ein Kreis bleibt ein Kreis
        let page = clip(r#"<path d="M0 0H100V100H0Z"/>"#, "");
        let d = format!(r#"{page}<g {on}>{wide}<circle cx="50" cy="50" r="50"/></g>"#);
        assert_eq!(seen(&d), (vec![[10, 10, 40, 15], [0, 0, 100, 100]], 0));
        // Kreis halb verdeckt: gefüllt eine geschlossene Form, als Linie ein offener Bogen
        let arc = |a: &str| read(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">{half}<g {on}><circle cx="20" cy="50" r="10" {a}/></g></svg>"#)).unwrap();
        for (a, closed) in [("", true), (r#"fill="none" stroke="red""#, false), (r#"style="fill:none""#, false)] {
            let d = arc(a);
            assert_eq!((d.paths.len(), d.circles.len(), d.paths[0].closed), (1, 0, closed), "{a}");
        }
        // Lage: die Maske wandert mit der Gruppe, ihre eigene Verschiebung zählt dazu
        assert_eq!(seen(&format!(r#"{half}<g {on} transform="translate(15 0)">{wide}</g>"#)).0, [[25, 10, 35, 15]]);
        assert_eq!(seen(&format!(r#"{}<g {on}>{wide}</g>"#, clip(r#"<rect width="20" height="100" transform="translate(5 0)"/>"#, r#"transform="translate(5 0)""#))).0, [[10, 10, 30, 15]]);
        // als Anteil am Element, auch an einer verschobenen Gruppe
        let part = clip(r#"<rect width=".5" height="1"/>"#, r#"clipPathUnits="objectBoundingBox""#);
        assert_eq!(seen(&format!(r#"{part}<rect {on} x="10" y="10" width="30" height="5" transform="translate(1 0)"/><g {on} transform="translate(2 0)">{wide}</g>"#)).0, [[11, 10, 26, 15], [12, 10, 27, 15]]);
        // zwei Formen und eine Maske an der Maske
        let two = clip(r#"<rect x="12" width="3" height="99"/><circle cx="30" cy="12" r="1"/>"#, "");
        assert_eq!(seen(&format!("{two}<g {on}>{wide}</g>")).0, [[12, 10, 15, 15], [29, 11, 31, 13]]);
        let both = format!(r##"{}<clipPath id="B"><rect x="15" width="50" height="99"/></clipPath>"##, clip(r#"<rect width="20" height="100"/>"#, r##"clip-path="url(#B)""##));
        assert_eq!(seen(&format!("{both}<g {on}>{wide}</g>")).0, [[15, 10, 20, 15]]);
        // leere Maske verdeckt alles, eine aus Text kann hier niemand lesen, eine auf sich selbst endet
        assert!(seen(&format!("{}<g {on}>{wide}</g>", clip("", ""))).0.is_empty());
        assert_eq!(seen(&format!("{}<g {on}>{wide}</g>", clip("<text>A</text>", ""))).0.len(), 1);
        assert_eq!(seen(&format!("{}<g {on}>{wide}</g>", clip(&format!(r#"<rect {on} width="20" height="100"/>"#), on))).0, [[10, 10, 20, 15]]);
        // Loch bleibt Loch: ein Ring, halb verdeckt, ist eine Form
        let ring = r#"<path d="M10 10h20v20h-20z M15 15v10h10v-10z"/>"#;
        let d = seen(&format!("{half}<g {on}>{ring}</g>"));
        assert_eq!(d, (vec![[10, 10, 20, 30]], 1));
    }

    /// Kennungen der Formen, die übrig bleiben (Kreise mit r = 1, 2, 3 …)
    fn left(css: &str, inner: &str) -> Vec<f64> {
        let d = read(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10">{css}{inner}</svg>"#)).unwrap();
        d.circles.iter().map(|c| c.c[2].round()).collect()
    }

    #[test]
    fn hidden_by_a_style_block() {
        // so schreibt Illustrator ausgeblendete Ebenen
        let ai = r#"<style type="text/css"> .st0{display:none;} .st1{display:inline;fill:#1D1D1B;} </style>"#;
        assert_eq!(left(ai, r#"<g class="st0"><circle class="st1" r="1"/></g><circle class="a st1" r="2"/><circle class="st" r="3"/>"#), [2.0, 3.0]);
        let one = |rules: &str, attrs: &str| left(&format!("<style><![CDATA[{rules}]]></style>"), &format!("<circle r=\"1\" {attrs}/>")).is_empty();
        assert!(one("circle.x , #b { visibility : HIDDEN }", r#"id="b""#) && one("circle.x{visibility:hidden}", r#"class="x""#) && one("circle{display:none!important}", r#"style="display:inline""#));
        assert!(!one("g.x{display:none}", r#"class="x""#) && !one(".x.y{display:none}", r#"class="x""#) && one(".x.y{display:none}", r#"class="y x""#));
        // Vorrang: style="…", dann <style> (Kennung vor Klasse vor Element, sonst die spätere), dann die Eigenschaft
        assert!(!one(".x{display:none}", r#"class="x" style="display: inline""#) && one(".x{display:inline}", r#"class="x" style="display:none""#));
        assert!(!one(".x{display:inline}", r#"class="x" display="none""#) && one("", r#"display="none""#) && one("", r#"style="visibility:hidden""#));
        assert!(!one("#b{display:inline} .x{display:none} circle{display:none}", r#"id="b" class="x""#) && one(".x{display:inline}.y{display:none}", r#"class="x y""#) && !one(".y{display:none}.x{display:inline}", r#"class="x y""#));
        // was hier nicht gemeint ist: Druck, verschachtelte Auswahl, Kommentare, kaputte Blöcke
        for r in ["@media print{.x{display:none}}", "g .x{display:none}", "g>.x{display:none}", ".x:hover{display:none}", "/* .x{display:none} */", ".x{fill:none}", ".x{", "}{", "@import url(a);", ".{display:none}"] {
            assert!(!one(r, r#"class="x""#), "{r}");
        }
        assert!(one("@import url(a); <!-- @media print{.x{display:inline}} .x{display:none} -->", r#"class="x""#));
    }
}
