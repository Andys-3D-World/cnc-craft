//! EINZELLINIEN-SCHRIFT – Zwilling von `src/editor/singleLine.ts` (Relief SingleLine, SIL OFL): die SVG-Schrift lesen
//! (Zeichen, Breiten, Unterschneidung) und Text in offene Linien umwandeln (mm, Y nach oben, linke untere Ecke = 0,0).
//!
//! Die Schrift-Datei `public/fonts/reliefsingleline/ReliefSingleLine-Regular.svg` ist hier fest eingebaut (das Fenster
//! lädt dieselbe Datei). Den SVG-Text liest im Fenster der Browser (DOMParser) – hier ein kleiner Leser für die paar
//! Elemente der Schrift (font, font-face, glyph, hkern) mit `&#x…;`-Zeichen. Pfade über importsvg.rs (parsePathData).
//! Nur Vergleich: gezeichnet wird weiter, was das Fenster rechnet. Fälle: `tests/fixtures/singleline-cases.json.gz`.

use crate::gcodelint::js_space;
use crate::importdxf::parse_float;
use crate::importsvg::{parse_path_data, Sub};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Name der Schrift im Fenster (SINGLE_LINE_FONT in fonts.ts)
pub const SINGLE_LINE_FONT: &str = "Relief SingleLine";
const FONT_SVG: &str = include_str!("../../public/fonts/reliefsingleline/ReliefSingleLine-Regular.svg");

struct Glyph {
    name: String,
    adv: f64,
    paths: Vec<Sub>,
}
struct Font {
    glyphs: Vec<Glyph>,
    /// Zeichen → Glyphe (nur Einzelzeichen, die erste gewinnt)
    by_char: HashMap<String, usize>,
    kern: HashMap<String, f64>,
    def_adv: f64,
    cap_height: f64,
}

/// `&#x41;`, `&#65;`, `&amp;` … in einem Attribut-Wert
fn decode(v: &str) -> String {
    let mut out = String::new();
    let mut rest = v;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(j) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let ent = &tail[1..j];
        let ch = if let Some(h) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
            u32::from_str_radix(h, 16).ok().and_then(char::from_u32)
        } else if let Some(d) = ent.strip_prefix('#') {
            d.parse::<u32>().ok().and_then(char::from_u32)
        } else {
            match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => None,
            }
        };
        match ch {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=j]),
        }
        rest = &tail[j + 1..];
    }
    out.push_str(rest);
    out
}

/// Alle Elemente `<name a="…" …>` der Reihe nach (Name, Attribute); Kommentare, `<?…?>`, `<!…>` und End-Tags fallen weg
fn tags(text: &str) -> Vec<(String, HashMap<String, String>)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(k) = text[i..].find('<') {
        i += k + 1;
        if i >= b.len() {
            break;
        }
        if text[i..].starts_with("!--") {
            i = text[i..].find("-->").map(|e| i + e + 3).unwrap_or(b.len());
            continue;
        }
        if matches!(b[i], b'?' | b'!' | b'/') {
            continue;
        }
        let st = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
            i += 1;
        }
        let name = text[st..i].to_string();
        let mut attrs = HashMap::new();
        loop {
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= b.len() || b[i] == b'>' || b[i] == b'/' {
                break;
            }
            let ks = i;
            while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                i += 1;
            }
            let key = text[ks..i].to_string();
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= b.len() || b[i] != b'=' {
                continue;
            }
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= b.len() || (b[i] != b'"' && b[i] != b'\'') {
                break;
            }
            let q = b[i];
            let vs = i + 1;
            let ve = text[vs..].find(q as char).map(|e| vs + e).unwrap_or(b.len());
            // XML: Zeilenumbrüche und Tabulatoren in Attributen werden Leerzeichen
            let raw: String = text[vs..ve].chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect();
            attrs.insert(key, decode(&raw));
            i = ve + 1;
        }
        out.push((name, attrs));
    }
    out
}

/// parseSvgFont
fn parse_font(text: &str) -> Font {
    let all = tags(text);
    let attr = |name: &str, k: &str| all.iter().find(|t| t.0 == name).and_then(|t| t.1.get(k).cloned());
    let def_adv = parse_float(&attr("font", "horiz-adv-x").filter(|s| !s.is_empty()).unwrap_or_else(|| "500".into()));
    let cap_height = parse_float(&attr("font-face", "cap-height").filter(|s| !s.is_empty()).unwrap_or_else(|| "700".into()));
    let mut f = Font { glyphs: Vec::new(), by_char: HashMap::new(), kern: HashMap::new(), def_adv, cap_height };
    for (name, a) in all.iter().filter(|t| t.0 == "glyph") {
        let _ = name;
        let adv = parse_float(a.get("horiz-adv-x").map(String::as_str).unwrap_or(""));
        let g = Glyph {
            name: a.get("glyph-name").cloned().unwrap_or_default(),
            adv: if adv == 0.0 || adv.is_nan() { def_adv } else { adv },
            paths: parse_path_data(a.get("d").map(String::as_str).unwrap_or(""), 2.0),
        };
        f.glyphs.push(g);
        // nur Einzelzeichen (Ligaturen wie "fi" überspringen)
        if let Some(u) = a.get("unicode").filter(|u| !u.is_empty() && u.chars().count() == 1) {
            f.by_char.entry(u.clone()).or_insert(f.glyphs.len() - 1);
        }
    }
    let names = |v: Option<&String>| -> Vec<String> { v.map(|s| s.split(',').map(|x| crate::gcodelint::js_trim(x).to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default() };
    for (_, a) in all.iter().filter(|t| t.0 == "hkern") {
        let k = parse_float(a.get("k").filter(|s| !s.is_empty()).map(String::as_str).unwrap_or("0"));
        if k == 0.0 || k.is_nan() {
            continue;
        }
        let by_u = |u: &String| f.by_char.get(u).map(|&i| f.glyphs[i].name.clone()).unwrap_or_default();
        let mut left = names(a.get("g1"));
        left.extend(names(a.get("u1")).iter().map(by_u));
        let mut right = names(a.get("g2"));
        right.extend(names(a.get("u2")).iter().map(by_u));
        for l in &left {
            for r in &right {
                if !l.is_empty() && !r.is_empty() {
                    f.kern.insert(format!("{l}|{r}"), k);
                }
            }
        }
    }
    f
}

fn font() -> &'static Font {
    static F: OnceLock<Font> = OnceLock::new();
    F.get_or_init(|| parse_font(FONT_SVG))
}

/// Text-Einstellungen (TextParams in textTool.ts; Schrift und Fett spielen hier keine Rolle)
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TextParams {
    pub text: String,
    pub height_mm: f64,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub align: String,
    pub line_spacing: f64,
    pub letter_spacing: f64,
    /// feste Breite in mm, längere Zeilen brechen um; 0 = aus
    #[serde(default)]
    pub width_mm: f64,
}

/// Fertige Linien wie TracedText
pub struct Traced {
    pub loops: Vec<Vec<[f64; 2]>>,
    pub closed: Vec<bool>,
    pub glyph_of: Vec<f64>,
    pub baseline: f64,
    pub width: f64,
    pub height: f64,
}

/// traceSingleLine
pub fn trace(p: &TextParams) -> Traced {
    let font = font();
    let s = p.height_mm / font.cap_height;
    let ls = p.letter_spacing / s;
    let line_h = font.cap_height * (p.line_spacing / 100.0);
    let slant = if p.italic { 0.21 } else { 0.0 };
    let fallback = font.by_char.get("?").copied();
    let space_adv = font.by_char.get(" ").map(|&i| font.glyphs[i].adv).unwrap_or(font.def_adv);
    let text: String = p.text.chars().filter(|&c| c != '\r').collect();
    let lay = |line: &str| -> (Vec<(usize, f64)>, f64) {
            let mut items: Vec<(usize, f64)> = Vec::new();
            let mut x = 0.0;
            let mut prev: Option<usize> = None;
            for ch in line.chars() {
                let g = font.by_char.get(&ch.to_string()).copied().or(if js_space(ch) { None } else { fallback });
                let Some(g) = g else {
                    x += space_adv + ls;
                    prev = None;
                    continue;
                };
                if let Some(pv) = prev {
                    x -= font.kern.get(&format!("{}|{}", font.glyphs[pv].name, font.glyphs[g].name)).copied().unwrap_or(0.0);
                }
                items.push((g, x));
                x += font.glyphs[g].adv + ls;
                prev = Some(g);
            }
            // Math.max(0, x - ls): NaN bleibt NaN
            (items, crate::gcodesim::mx(0.0, x - ls))
    };
    let lines: Vec<(Vec<(usize, f64)>, f64)> =
        text.split('\n').flat_map(|l| crate::textwrap::wrap(l, p.width_mm / s, &mut |t| lay(t).1)).map(|l| lay(&l)).collect();
    // Math.max(0, ...widths): NaN gewinnt
    let mut max_w = 0.0f64;
    for l in &lines {
        max_w = crate::gcodesim::mx(max_w, l.1);
    }
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut closed = Vec::new();
    let mut glyph_of = Vec::new();
    let mut glyph_no = 0.0;
    for (i, (items, width)) in lines.iter().enumerate() {
        let dx = match p.align.as_str() {
            "center" => (max_w - width) / 2.0,
            "right" => max_w - width,
            _ => 0.0,
        };
        let base_y = -(i as f64) * line_h;
        for &(g, gx) in items {
            glyph_no += 1.0;
            for path in &font.glyphs[g].paths {
                glyph_of.push(glyph_no);
                loops.push(path.pts.iter().map(|q| [(q.x + gx + dx + q.y * slant) * s, (q.y + base_y) * s]).collect());
                closed.push(path.closed);
            }
        }
    }
    if loops.is_empty() {
        return Traced { loops, closed: Vec::new(), glyph_of: Vec::new(), baseline: f64::NAN, width: 0.0, height: 0.0 };
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for l in &loops {
        for q in l {
            if q[0] < min_x {
                min_x = q[0];
            }
            if q[0] > max_x {
                max_x = q[0];
            }
            if q[1] < min_y {
                min_y = q[1];
            }
            if q[1] > max_y {
                max_y = q[1];
            }
        }
    }
    let loops = loops.into_iter().map(|l| l.into_iter().map(|q| [q[0] - min_x, q[1] - min_y]).collect()).collect();
    Traced { loops, closed, glyph_of, baseline: -min_y, width: max_x - min_x, height: max_y - min_y }
}

/// TracedText als JSON (wie im Fenster; ohne Linien nur loops/holes/width/height)
pub fn traced_json(t: &Traced) -> Value {
    let loops: Vec<Value> = t.loops.iter().map(|l| json!(l.iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>())).collect();
    if loops.is_empty() {
        return json!({ "loops": [], "holes": [], "width": 0, "height": 0 });
    }
    json!({ "loops": loops, "holes": vec![false; t.loops.len()], "closed": t.closed, "glyphOf": t.glyph_of, "baseline": t.baseline, "width": t.width, "height": t.height })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        p: TextParams,
        want: Value,
    }

    #[test]
    fn font_is_read() {
        let f = font();
        assert_eq!((f.def_adv, f.cap_height), (280.0, 680.0));
        assert_eq!(f.glyphs.len(), 566);
        assert!(f.by_char.contains_key("Æ") && f.by_char.contains_key("A"));
        assert!(f.kern.get("A|T").is_some_and(|&k| k == 90.0));
        assert_eq!(decode("a&#x41;&#66;&amp;&lt;&bogus;z"), "aAB&<&bogus;z");
    }

    #[test]
    fn same_single_line_text_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/singleline-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 10, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            if let Some(d) = exact_diff(&traced_json(&trace(&c.p)), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
