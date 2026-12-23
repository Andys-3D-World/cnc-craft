//! PLY- UND GLB-IMPORT – zwei weitere 3D-Formate neben STL, 3MF und OBJ (meshimport.rs), ohne Fenster.
//!
//! PLY: Kopf als Text, danach Text oder Binärdaten (beide Byte-Reihenfolgen). Gelesen werden die Punkte (x, y, z) und die
//! Flächen, Vielecke aufgefächert wie bei OBJ; dazu Dreiecks-Streifen (`tristrips`, alte Scanner-Dateien). Alle anderen
//! Angaben (Farben, Normalen, Kanten) werden übersprungen. PLY kennt keine Einheit: gelesen als Millimeter.
//! GLB / GLTF (glTF 2.0): die Szene mit allen Verschiebungen, Drehungen und Größen. glTF rechnet in Metern mit Y nach oben –
//! hier werden daraus Millimeter mit Z nach oben. GLTF nur, wenn alles in der Datei steckt (Daten als base64-Text).
//! Gepackte Modelle (Draco, meshopt) lassen sich nicht lesen: eigene Meldung.
//!
//! Ergebnis wie dort: 9 Zahlen je Dreieck. Fehler sind Kennwörter, der Text dazu steht in modelcore.rs.
use serde_json::Value;

const MAX_TRIANGLES: usize = 5_000_000;
const MAX_POINTS: usize = 20_000_000;
const MAX_COORD: f64 = 1e9;
/// so tief dürfen Teile einer GLB-Szene ineinander stecken
const MAX_DEPTH: usize = 64;

type M4 = [f64; 16];

fn tri(out: &mut Vec<f32>, p: [[f64; 3]; 3]) -> Result<(), String> {
    if out.len() / 9 >= MAX_TRIANGLES {
        return Err("tooMany".into());
    }
    out.extend(p.iter().flatten().map(|v| *v as f32));
    Ok(())
}

// ------------------------------------------------------------------ PLY

#[derive(Clone, Copy, PartialEq, Debug)]
enum Num {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Num {
    fn of(s: &str) -> Option<Num> {
        Some(match s {
            "char" | "int8" => Num::I8,
            "uchar" | "uint8" => Num::U8,
            "short" | "int16" => Num::I16,
            "ushort" | "uint16" => Num::U16,
            "int" | "int32" => Num::I32,
            "uint" | "uint32" => Num::U32,
            "float" | "float32" => Num::F32,
            "double" | "float64" => Num::F64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self {
            Num::I8 | Num::U8 => 1,
            Num::I16 | Num::U16 => 2,
            Num::I32 | Num::U32 | Num::F32 => 4,
            Num::F64 => 8,
        }
    }
    fn read(self, b: &[u8], big: bool) -> f64 {
        let mut a = [0u8; 8];
        let n = self.size();
        a[..n].copy_from_slice(&b[..n]);
        if big {
            a[..n].reverse();
        }
        match self {
            Num::I8 => a[0] as i8 as f64,
            Num::U8 => a[0] as f64,
            Num::I16 => i16::from_le_bytes([a[0], a[1]]) as f64,
            Num::U16 => u16::from_le_bytes([a[0], a[1]]) as f64,
            Num::I32 => i32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64,
            Num::U32 => u32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64,
            Num::F32 => f32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64,
            Num::F64 => f64::from_le_bytes(a),
        }
    }
}

struct Prop {
    name: String,
    /// bei einer Liste: Art der Anzahl
    count: Option<Num>,
    kind: Num,
}

struct Element {
    name: String,
    n: usize,
    props: Vec<Prop>,
}

/// Werte der Reihe nach, aus Text oder Binärdaten
struct Values<'a> {
    b: &'a [u8],
    at: usize,
    text: bool,
    big: bool,
}

impl Values<'_> {
    fn next(&mut self, k: Num) -> Result<f64, String> {
        let broken = || "broken".to_string();
        if self.text {
            while self.b.get(self.at).is_some_and(u8::is_ascii_whitespace) {
                self.at += 1;
            }
            let from = self.at;
            while self.b.get(self.at).is_some_and(|c| !c.is_ascii_whitespace()) {
                self.at += 1;
            }
            return std::str::from_utf8(&self.b[from..self.at]).ok().and_then(|s| s.parse().ok()).ok_or_else(broken);
        }
        let b = self.b.get(self.at..self.at + k.size()).ok_or_else(broken)?;
        self.at += k.size();
        Ok(k.read(b, self.big))
    }
    /// so viele Werte können höchstens noch kommen (gegen erfundene Anzahlen im Kopf)
    fn left(&self) -> usize {
        self.b.len() - self.at.min(self.b.len())
    }
}

/// Kopf lesen: Bestandteile, Text?, höchstes Byte zuerst?, Anfang der Daten
fn ply_head(b: &[u8]) -> Result<(Vec<Element>, bool, bool, usize), String> {
    let mut at = 0;
    let mut els: Vec<Element> = vec![];
    let mut form = None;
    let mut first = true;
    loop {
        let rest = b.get(at..).filter(|r| !r.is_empty()).ok_or("notPly")?;
        // Zeilenende: \n, \r\n oder nur \r (alte Mac-Dateien)
        let end = rest.iter().take(4096).position(|c| *c == b'\n' || *c == b'\r').ok_or("notPly")?;
        let line = String::from_utf8_lossy(&rest[..end]).to_string();
        at += end + if rest[end] == b'\r' && rest.get(end + 1) == Some(&b'\n') { 2 } else { 1 };
        let w: Vec<&str> = line.split_whitespace().collect();
        if first {
            if w != ["ply"] {
                return Err("notPly".into());
            }
            first = false;
            continue;
        }
        match w.as_slice() {
            ["format", f, ..] => {
                form = Some(match *f {
                    "ascii" => (true, false),
                    "binary_little_endian" => (false, false),
                    "binary_big_endian" => (false, true),
                    _ => return Err("broken".into()),
                })
            }
            ["element", name, n] => els.push(Element { name: name.to_string(), n: n.parse().map_err(|_| "broken")?, props: vec![] }),
            ["property", "list", c, k, name] => {
                let p = Prop { name: name.to_string(), count: Some(Num::of(c).ok_or("broken")?), kind: Num::of(k).ok_or("broken")? };
                els.last_mut().ok_or("broken")?.props.push(p);
            }
            ["property", k, name] => {
                let p = Prop { name: name.to_string(), count: None, kind: Num::of(k).ok_or("broken")? };
                els.last_mut().ok_or("broken")?.props.push(p);
            }
            ["end_header"] => break,
            // comment, obj_info und Unbekanntes
            _ => {}
        }
        if els.len() > 64 || els.last().is_some_and(|e| e.props.len() > 256) {
            return Err("broken".into());
        }
    }
    let (text, big) = form.ok_or("broken")?;
    Ok((els, text, big, at))
}

pub fn parse_ply(b: &[u8]) -> Result<Vec<f32>, String> {
    let (els, text, big, at) = ply_head(b)?;
    let mut v = Values { b, at, text, big };
    let mut pts: Vec<[f64; 3]> = vec![];
    // Flächen dürfen vor den Punkten stehen: erst sammeln, dann auflösen
    let mut faces: Vec<[usize; 3]> = vec![];
    let index = |x: f64| if x >= 0.0 && x.fract() == 0.0 && x < 4294967296.0 { Ok(x as usize) } else { Err("broken".to_string()) };
    for e in &els {
        if e.props.is_empty() {
            continue;
        }
        if e.n > v.left() {
            return Err("broken".into());
        }
        let vertex = e.name == "vertex";
        let axis: Vec<Option<usize>> = e.props.iter().map(|p| ["x", "y", "z"].iter().position(|a| vertex && p.count.is_none() && *a == p.name)).collect();
        if vertex {
            if (0..3).any(|a| !axis.contains(&Some(a))) {
                return Err("noVertices".into());
            }
            if e.n > MAX_POINTS {
                return Err("tooMany".into());
            }
            pts.reserve(e.n);
        }
        let mut list: Vec<f64> = vec![];
        for _ in 0..e.n {
            let mut p = [0.0; 3];
            for (q, ax) in e.props.iter().zip(&axis) {
                let Some(c) = q.count else {
                    let x = v.next(q.kind)?;
                    if let Some(a) = ax {
                        if !x.is_finite() || x.abs() > MAX_COORD {
                            return Err("broken".into());
                        }
                        p[*a] = x;
                    }
                    continue;
                };
                let n = index(v.next(c)?)?;
                if n > v.left() {
                    return Err("broken".into());
                }
                list.clear();
                for _ in 0..n {
                    list.push(v.next(q.kind)?);
                }
                if !["vertex_indices", "vertex_index"].contains(&q.name.as_str()) {
                    continue;
                }
                match e.name.as_str() {
                    "face" => {
                        for k in 1..n.max(2) - 1 {
                            faces.push([index(list[0])?, index(list[k])?, index(list[k + 1])?]);
                        }
                    }
                    // Streifen: jedes weitere Dreieck dreht sich um, -1 fängt neu an
                    "tristrips" => {
                        for part in list.split(|x| *x < 0.0) {
                            for (k, w) in part.windows(3).enumerate() {
                                let (a, b) = if k % 2 == 0 { (w[0], w[1]) } else { (w[1], w[0]) };
                                faces.push([index(a)?, index(b)?, index(w[2])?]);
                            }
                        }
                    }
                    _ => {}
                }
                if faces.len() > MAX_TRIANGLES {
                    return Err("tooMany".into());
                }
            }
            if vertex {
                pts.push(p);
            }
        }
    }
    if pts.is_empty() {
        return Err("noVertices".into());
    }
    if faces.is_empty() {
        return Err("noFaces".into());
    }
    let mut out = Vec::with_capacity(faces.len() * 9);
    for f in faces {
        if f[0] == f[1] || f[1] == f[2] || f[0] == f[2] {
            continue;
        }
        let at = |i: usize| pts.get(i).copied().ok_or("broken");
        tri(&mut out, [at(f[0])?, at(f[1])?, at(f[2])?])?;
    }
    Ok(out)
}

// ------------------------------------------------------------------ GLB und GLTF

const ONE: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// a · b, Spalten hintereinander wie in glTF
fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}
fn apply(m: &M4, p: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r])
}
fn mirrored(m: &M4) -> bool {
    m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2]) + m[8] * (m[1] * m[6] - m[5] * m[2]) < 0.0
}
fn nums<const N: usize>(v: &Value) -> Option<[f64; N]> {
    let a = v.as_array().filter(|a| a.len() == N)?;
    let mut o = [0.0; N];
    for (x, y) in o.iter_mut().zip(a) {
        *x = y.as_f64().filter(|f| f.is_finite())?;
    }
    Some(o)
}
/// Lage eines Teils: fertige Matrix oder Verschiebung · Drehung · Größe
fn placed(n: &Value) -> M4 {
    if let Some(m) = nums::<16>(&n["matrix"]) {
        return m;
    }
    let t = nums::<3>(&n["translation"]).unwrap_or([0.0; 3]);
    let [x, y, z, w] = nums::<4>(&n["rotation"]).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let s = nums::<3>(&n["scale"]).unwrap_or([1.0; 3]);
    [
        (1.0 - 2.0 * (y * y + z * z)) * s[0], 2.0 * (x * y + z * w) * s[0], 2.0 * (x * z - y * w) * s[0], 0.0,
        2.0 * (x * y - z * w) * s[1], (1.0 - 2.0 * (x * x + z * z)) * s[1], 2.0 * (y * z + x * w) * s[1], 0.0,
        2.0 * (x * z + y * w) * s[2], 2.0 * (y * z - x * w) * s[2], (1.0 - 2.0 * (x * x + y * y)) * s[2], 0.0,
        t[0], t[1], t[2], 1.0,
    ]
}

struct Gltf<'a> {
    j: &'a Value,
    bufs: Vec<std::borrow::Cow<'a, [u8]>>,
}

fn us(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|x| usize::try_from(x).ok())
}

impl Gltf<'_> {
    /// Zahlen einer Tabelle (accessor): `n` Werte je Eintrag
    fn table(&self, i: &Value, n: usize, kind: &str) -> Result<Vec<f64>, String> {
        let broken = || "broken".to_string();
        let a = &self.j["accessors"][us(i).ok_or_else(broken)?];
        let count = us(&a["count"]).ok_or_else(broken)?;
        if a["type"] != kind {
            return Err(broken());
        }
        if count > MAX_POINTS {
            return Err("tooMany".into());
        }
        let mut out = match us(&a["bufferView"]) {
            Some(_) => self.view(a, a, count, n)?,
            None => vec![0.0; count * n],
        };
        // nur einzelne Werte ersetzt
        let s = &a["sparse"];
        if s.is_object() {
            let m = us(&s["count"]).filter(|m| *m <= count).ok_or_else(broken)?;
            let at = self.view(&s["indices"], &s["indices"], m, 1)?;
            let new = self.view(&s["values"], a, m, n)?;
            for (k, i) in at.iter().enumerate() {
                let i = *i as usize * n;
                out.get_mut(i..i + n).ok_or_else(broken)?.copy_from_slice(&new[k * n..(k + 1) * n]);
            }
        }
        Ok(out)
    }
    /// `count` Einträge aus dem Bereich, den `place` nennt; Art der Zahlen steht in `form`
    fn view(&self, place: &Value, form: &Value, count: usize, n: usize) -> Result<Vec<f64>, String> {
        let broken = || "broken".to_string();
        let v = &self.j["bufferViews"][us(&place["bufferView"]).ok_or_else(broken)?];
        let (kind, full) = match us(&form["componentType"]) {
            Some(5120) => (Num::I8, 127.0),
            Some(5121) => (Num::U8, 255.0),
            Some(5122) => (Num::I16, 32767.0),
            Some(5123) => (Num::U16, 65535.0),
            Some(5125) => (Num::U32, 1.0),
            Some(5126) => (Num::F32, 1.0),
            _ => return Err(broken()),
        };
        // ganze Zahlen als Anteil von 1 (KHR_mesh_quantization)
        let part = form["normalized"] == true && full > 1.0;
        let buf = self.bufs.get(us(&v["buffer"]).unwrap_or(0)).ok_or_else(broken)?;
        let from = us(&v["byteOffset"]).unwrap_or(0);
        let len = us(&v["byteLength"]).ok_or_else(broken)?;
        let b = from.checked_add(len).and_then(|to| buf.get(from..to)).ok_or_else(broken)?;
        let step = us(&v["byteStride"]).filter(|s| *s > 0).unwrap_or(n * kind.size());
        let start = us(&place["byteOffset"]).unwrap_or(0);
        let mut out = Vec::with_capacity((count * n).min(b.len()));
        for i in 0..count {
            let at = i.checked_mul(step).and_then(|x| x.checked_add(start)).ok_or_else(broken)?;
            let e = b.get(at..).and_then(|r| r.get(..n * kind.size())).ok_or_else(broken)?;
            for c in e.chunks_exact(kind.size()) {
                let x = kind.read(c, false);
                out.push(if part { (x / full).max(-1.0) } else { x });
            }
        }
        Ok(out)
    }
    fn node(&self, i: usize, up: &M4, depth: usize, left: &mut usize, out: &mut Vec<f32>) -> Result<(), String> {
        if depth > MAX_DEPTH || *left == 0 {
            return Err("broken".into());
        }
        *left -= 1;
        let n = self.j["nodes"].get(i).ok_or("broken")?;
        let m = mul(up, &placed(n));
        if let Some(k) = us(&n["mesh"]) {
            for p in self.j["meshes"][k]["primitives"].as_array().into_iter().flatten() {
                self.primitive(p, &m, out)?;
            }
        }
        for c in n["children"].as_array().into_iter().flatten() {
            self.node(us(c).ok_or("broken")?, &m, depth + 1, left, out)?;
        }
        Ok(())
    }
    fn primitive(&self, p: &Value, m: &M4, out: &mut Vec<f32>) -> Result<(), String> {
        let mode = us(&p["mode"]).unwrap_or(4);
        // 0–3: Punkte und Linien
        if !(4..=6).contains(&mode) || p["attributes"]["POSITION"].is_null() {
            return Ok(());
        }
        let pos = self.table(&p["attributes"]["POSITION"], 3, "VEC3")?;
        let mut pts = Vec::with_capacity(pos.len() / 3);
        for c in pos.chunks_exact(3) {
            let q = apply(m, [c[0], c[1], c[2]]);
            if q.iter().any(|v| !v.is_finite() || v.abs() > MAX_COORD) {
                return Err("broken".into());
            }
            pts.push(q);
        }
        let idx: Vec<usize> = if p["indices"].is_null() { (0..pts.len()).collect() } else { self.table(&p["indices"], 1, "SCALAR")?.into_iter().map(|x| x as usize).collect() };
        let flip = mirrored(m);
        let mut add = |a: usize, b: usize, c: usize| {
            if a == b || b == c || a == c {
                return Ok(());
            }
            let at = |i: usize| pts.get(i).copied().ok_or("broken");
            let (b, c) = if flip { (c, b) } else { (b, c) };
            tri(out, [at(a)?, at(b)?, at(c)?])
        };
        match mode {
            4 => idx.chunks_exact(3).try_for_each(|t| add(t[0], t[1], t[2])),
            5 => idx.windows(3).enumerate().try_for_each(|(k, t)| if k % 2 == 0 { add(t[0], t[1], t[2]) } else { add(t[1], t[0], t[2]) }),
            _ => idx.get(1..).unwrap_or(&[]).windows(2).try_for_each(|t| add(idx[0], t[0], t[1])),
        }
    }
}

/// base64 (mit oder ohne „=“ am Ende)
fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6 | v as u32) & 0xff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// GLB (alles in einer Datei) oder GLTF (Text mit eingebetteten Daten)
pub fn parse_glb(b: &[u8]) -> Result<Vec<f32>, String> {
    let (json, bin): (&[u8], &[u8]) = if b.starts_with(b"glTF") {
        let word = |at: usize| b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize).ok_or_else(|| "broken".to_string());
        if word(4)? != 2 {
            return Err("oldGlb".into());
        }
        let (mut at, mut json, mut bin) = (12, None, &b[..0]);
        while at + 8 <= b.len() {
            let (len, kind) = (word(at)?, word(at + 4)?);
            let part = (at + 8).checked_add(len).and_then(|to| b.get(at + 8..to)).ok_or("broken")?;
            match kind {
                0x4E4F_534A if json.is_none() => json = Some(part),
                0x004E_4942 if bin.is_empty() => bin = part,
                _ => {}
            }
            // Teile enden auf Vielfachen von 4, manche Programme vergessen das Auffüllen in der Länge
            at += 8 + len.next_multiple_of(4);
        }
        (json.ok_or("broken")?, bin)
    } else {
        (b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b), &b[..0])
    };
    let j: Value = serde_json::from_slice(json).map_err(|_| "broken")?;
    if j["asset"]["version"].as_str().is_none_or(|v| !v.starts_with("2.")) {
        return Err("oldGlb".into());
    }
    if j["extensionsRequired"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|e| e.contains("draco") || e.contains("meshopt")) {
        return Err("packed".into());
    }
    let mut bufs = vec![];
    for (i, f) in j["buffers"].as_array().into_iter().flatten().enumerate() {
        bufs.push(match f["uri"].as_str() {
            Some(u) => match u.strip_prefix("data:").and_then(|d| d.split_once(";base64,")) {
                Some((_, d)) => std::borrow::Cow::Owned(base64(d).ok_or("broken")?),
                // zweite Datei daneben: hier kommt nur eine an
                None => return Err("otherFile".into()),
            },
            None if i == 0 => std::borrow::Cow::Borrowed(bin),
            None => return Err("broken".into()),
        });
    }
    let g = Gltf { j: &j, bufs };
    let nodes = j["nodes"].as_array().map_or(0, Vec::len);
    let roots: Vec<usize> = match j["scenes"].get(us(&j["scene"]).unwrap_or(0)) {
        Some(s) => s["nodes"].as_array().into_iter().flatten().filter_map(us).collect(),
        // ohne Szene: alles, was in keinem anderen Teil steckt
        None => {
            let inside: std::collections::HashSet<usize> = j["nodes"].as_array().into_iter().flatten().flat_map(|n| n["children"].as_array().into_iter().flatten()).filter_map(us).collect();
            (0..nodes).filter(|i| !inside.contains(i)).collect()
        }
    };
    // Meter mit Y nach oben → Millimeter mit Z nach oben: (x, y, z) wird (x, −z, y)
    let turn: M4 = [1000.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1000.0, 0.0, 0.0, -1000.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let mut out = vec![];
    // jedes Teil kommt höchstens einmal vor (sonst wäre es ein Kreis)
    let mut left = nodes;
    for r in roots {
        g.node(r, &turn, 0, &mut left, &mut out)?;
    }
    if nodes == 0 {
        for p in j["meshes"].as_array().into_iter().flatten().flat_map(|m| m["primitives"].as_array().into_iter().flatten()) {
            g.primitive(p, &mul(&turn, &ONE), &mut out)?;
        }
    }
    if out.is_empty() {
        return Err("noFaces".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn size(p: &[f32]) -> [f64; 3] {
        let s = crate::meshimport::summary(p);
        [0, 1, 2].map(|i| ((s.max[i] - s.min[i]) * 1000.0).round() / 1000.0)
    }
    /// Rauminhalt mit Vorzeichen: positiv heißt, alle Dreiecke schauen nach außen
    fn volume(p: &[f32]) -> f64 {
        p.chunks_exact(9)
            .map(|t| {
                let t: Vec<f64> = t.iter().map(|v| *v as f64).collect();
                (t[0] * (t[4] * t[8] - t[5] * t[7]) - t[1] * (t[3] * t[8] - t[5] * t[6]) + t[2] * (t[3] * t[7] - t[4] * t[6])) / 6.0
            })
            .sum()
    }
    /// Quader w × d × h: 8 Ecken, 6 Vierecke nach außen
    fn block(w: f64, d: f64, h: f64) -> (Vec<[f64; 3]>, [[usize; 4]; 6]) {
        let p = (0..8).map(|i| [if i & 1 > 0 { w } else { 0.0 }, if i & 2 > 0 { d } else { 0.0 }, if i & 4 > 0 { h } else { 0.0 }]).collect();
        (p, [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]])
    }
    fn ply_text() -> String {
        let (p, f) = block(30.0, 20.0, 10.0);
        let mut s = String::from("ply\nformat ascii 1.0\ncomment made by hand\nelement vertex 8\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nelement face 6\nproperty list uchar int vertex_indices\nelement edge 1\nproperty int vertex1\nend_header\n");
        p.iter().for_each(|q| s += &format!("{} {} {} 200\n", q[0], q[1], q[2]));
        f.iter().for_each(|q| s += &format!("4 {} {} {} {}\n", q[0], q[1], q[2], q[3]));
        s + "3\n"
    }
    fn ply_binary(big: bool) -> Vec<u8> {
        let (p, f) = block(30.0, 20.0, 10.0);
        // Flächen zuerst, Punkte mit Normale davor und als double
        let form = if big { "binary_big_endian" } else { "binary_little_endian" };
        let mut b = format!("ply\r\nformat {form} 1.0\r\nelement face 6\r\nproperty uchar flags\r\nproperty list uchar uint vertex_index\r\nelement vertex 8\r\nproperty short nx\r\nproperty double x\r\nproperty double y\r\nproperty double z\r\nend_header\r\n").into_bytes();
        let mut put = |mut x: Vec<u8>| {
            if big {
                x.reverse();
            }
            b.extend(x);
        };
        for q in f {
            put(vec![7]);
            put(vec![4]);
            q.iter().for_each(|i| put((*i as u32).to_le_bytes().to_vec()));
        }
        for q in p {
            put(1i16.to_le_bytes().to_vec());
            q.iter().for_each(|v| put(v.to_le_bytes().to_vec()));
        }
        b
    }

    #[test]
    fn ply_as_text_and_binary() {
        for b in [ply_text().into_bytes(), ply_text().replace('\n', "\r\n").into_bytes(), ply_binary(false), ply_binary(true)] {
            let t = parse_ply(&b).unwrap();
            assert_eq!(t.len(), 12 * 9);
            assert_eq!(size(&t), [30.0, 20.0, 10.0]);
            assert!((volume(&t) - 6000.0).abs() < 1e-6);
        }
    }

    #[test]
    fn ply_strips_and_broken_files() {
        let strip = "ply\nformat ascii 1.0\nelement vertex 5\nproperty float x\nproperty float y\nproperty float z\nelement tristrips 1\nproperty list int int vertex_indices\nend_header\n0 0 0\n10 0 0\n0 10 0\n10 10 0\n5 5 5\n8 0 1 2 3 -1 0 1 4\n";
        let t = parse_ply(strip.as_bytes()).unwrap();
        assert_eq!(t.len(), 3 * 9);
        // beide Dreiecke des Streifens drehen gleich herum (Fläche nach oben)
        let up = |t: &[f32]| (t[3] - t[0]) * (t[7] - t[1]) - (t[4] - t[1]) * (t[6] - t[0]) > 0.0;
        assert!(up(&t[..9]) && up(&t[9..18]));
        let e = |s: &str| parse_ply(s.as_bytes()).unwrap_err();
        assert_eq!(e("solid x\n"), "notPly");
        assert_eq!(e(""), "notPly");
        let text = ply_text();
        assert_eq!(e(&text.replace("4 0 2 3 1", "4 0 2 3 9")), "broken");
        assert_eq!(e(&text.replace("4 0 2 3 1", "4 0 2 3 -1")), "broken");
        assert_eq!(e(&text.replace("element vertex 8", "element vertex 4000000000")), "broken");
        assert_eq!(e(&text.replace("property float z", "property float w")), "noVertices");
        assert_eq!(e(&text.replace("30 20 10", "nan 20 10")), "broken");
        // Punktwolke
        let cloud = text.replace("element face 6", "element face 0");
        assert_eq!(e(&cloud[..cloud.find("4 0 2 3 1").unwrap()].replace("element edge 1", "element edge 0")), "noFaces");
        // an jeder Stelle abgeschnitten oder ein Byte verändert: nie ein Absturz
        for b in [text.into_bytes(), ply_binary(false)] {
            for i in 0..b.len() {
                let _ = parse_ply(&b[..i]);
                let mut c = b.clone();
                c[i] = c[i].wrapping_mul(31).wrapping_add(7);
                let _ = parse_ply(&c);
            }
        }
    }

    /// Quader als GLB: Punkte in Metern (Y oben), Nummern als u16, dazu die Teile der Szene
    fn glb(nodes: Value, more: impl Fn(&mut Value)) -> Vec<u8> {
        // in glTF liegt die Höhe in Y und die Tiefe in −Z
        let (p, f) = block(0.03, 0.02, 0.01);
        let mut bin: Vec<u8> = vec![];
        p.iter().flat_map(|q| [q[0], q[2], -q[1]]).for_each(|v| bin.extend((v as f32).to_le_bytes()));
        f.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).for_each(|i| bin.extend((i as u16).to_le_bytes()));
        let mut j = json!({
            "asset": { "version": "2.0" }, "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": nodes,
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3" }, { "bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR" }],
            "bufferViews": [{ "buffer": 0, "byteLength": 96 }, { "buffer": 0, "byteOffset": 96, "byteLength": 72 }],
            "buffers": [{ "byteLength": bin.len() }],
        });
        more(&mut j);
        pack(&j, &bin)
    }
    fn pack(j: &Value, bin: &[u8]) -> Vec<u8> {
        let mut t = j.to_string().into_bytes();
        while t.len() % 4 > 0 {
            t.push(b' ');
        }
        let mut b = b"glTF".to_vec();
        b.extend(2u32.to_le_bytes());
        b.extend(((28 + t.len() + bin.len()) as u32).to_le_bytes());
        for (k, d) in [(0x4E4F_534Au32, &t[..]), (0x004E_4942, bin)] {
            b.extend((d.len() as u32).to_le_bytes());
            b.extend(k.to_le_bytes());
            b.extend(d);
        }
        b
    }

    #[test]
    fn glb_in_millimetres_with_z_up() {
        let t = parse_glb(&glb(json!([{ "mesh": 0 }]), |_| {})).unwrap();
        assert_eq!(t.len(), 12 * 9);
        assert_eq!(size(&t), [30.0, 20.0, 10.0]);
        assert!((volume(&t) - 6000.0).abs() < 0.01, "{}", volume(&t));
    }

    #[test]
    fn glb_parts_are_moved_turned_and_mirrored() {
        // außen verschoben und verdoppelt, innen um Y (dort oben) gedreht; daneben ein gespiegeltes Teil
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let n = json!([{ "translation": [1, 0, 0], "scale": [2, 2, 2], "children": [1] }, { "rotation": [0, h, 0, h], "mesh": 0 }]);
        let t = parse_glb(&glb(n, |_| {})).unwrap();
        assert_eq!(size(&t), [40.0, 60.0, 20.0]);
        assert!((volume(&t) - 48000.0).abs() < 0.1);
        assert!(crate::meshimport::summary(&t).min[0] > 900.0);
        let t = parse_glb(&glb(json!([{ "scale": [-1, 1, 1], "mesh": 0 }]), |_| {})).unwrap();
        assert!((volume(&t) - 6000.0).abs() < 0.01, "a mirrored part must not be inside out");
        // dieselbe Lage als Matrix
        let m = json!([{ "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0.5, 0, 0, 1], "mesh": 0 }]);
        assert!((crate::meshimport::summary(&parse_glb(&glb(m, |_| {})).unwrap()).min[0] - 500.0).abs() < 1e-3);
        // ohne Szene zählt jedes oberste Teil einmal
        let n = json!([{ "children": [1] }, { "mesh": 0 }]);
        let t = parse_glb(&glb(n, |j| drop(j.as_object_mut().unwrap().remove("scenes")))).unwrap();
        assert_eq!(t.len(), 12 * 9);
    }

    #[test]
    fn gltf_with_everything_inside() {
        let b = glb(json!([{ "mesh": 0 }]), |_| {});
        let len = u32::from_le_bytes([b[12], b[13], b[14], b[15]]) as usize;
        let mut j: Value = serde_json::from_slice(&b[20..20 + len]).unwrap();
        let abc = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let text: String = b[28 + len..].chunks(3).flat_map(|c| {
            let x = c.iter().fold(0u32, |a, v| a << 8 | *v as u32) << (8 * (3 - c.len()));
            (0..4).map(move |k| if k <= c.len() { abc[(x >> (18 - 6 * k) & 63) as usize] as char } else { '=' })
        }).collect();
        j["buffers"][0]["uri"] = json!(format!("data:application/octet-stream;base64,{text}"));
        let t = parse_glb(j.to_string().as_bytes()).unwrap();
        assert_eq!(size(&t), [30.0, 20.0, 10.0]);
        j["buffers"][0]["uri"] = json!("model.bin");
        assert_eq!(parse_glb(j.to_string().as_bytes()).unwrap_err(), "otherFile");
    }

    #[test]
    fn glb_that_cannot_be_read() {
        let one = json!([{ "mesh": 0 }]);
        let e = |b: &[u8]| parse_glb(b).unwrap_err();
        assert_eq!(e(&glb(one.clone(), |j| j["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]))), "packed");
        assert_eq!(e(&glb(one.clone(), |j| j["asset"]["version"] = json!("1.0"))), "oldGlb");
        assert_eq!(e(&glb(one.clone(), |j| j["meshes"][0]["primitives"][0]["mode"] = json!(1))), "noFaces");
        assert_eq!(e(&glb(one.clone(), |j| j["accessors"][0]["count"] = json!(9))), "broken");
        assert_eq!(e(&glb(one.clone(), |j| j["accessors"][1]["count"] = json!(99999999999u64))), "tooMany");
        // Teile im Kreis
        assert_eq!(e(&glb(json!([{ "children": [1] }, { "children": [0], "mesh": 0 }]), |_| {})), "broken");
        assert_eq!(e(b"hello"), "broken");
        let b = glb(one, |_| {});
        for i in 0..b.len() {
            let _ = parse_glb(&b[..i]);
            let mut c = b.clone();
            c[i] = c[i].wrapping_mul(31).wrapping_add(7);
            let _ = parse_glb(&c);
        }
    }
}
