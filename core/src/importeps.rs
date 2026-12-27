//! EPS/PS-IMPORT: ein kleiner PostScript-Rechner. EPS ist keine Liste von Linien, sondern ein Programm: Jede Datei bringt ihre
//! eigenen Kurzbefehle mit („m“, „l“, „c“ …). Darum werden Stapel, Wörterbücher, Schleifen, Umrechnungen und die Pfad-Befehle
//! wirklich ausgeführt; herausgegeben wird, was gefüllt oder gestrichen wird.
//!
//! Fremde Dateien: Es gibt hier keine Befehle für Dateien, Geräte oder das Netz. Schritte, Zeit, Speicher und Tiefe sind
//! begrenzt, ein Fehler überspringt nur den Befehl. Text, Bilder und eingebettete Schriften werden übersprungen und gezählt.
use crate::importclip::{Clip, Paint};
use crate::importpdf::Path;
use crate::importplt::{Pt, CURVE_TOL};
use crate::importsvg::flatten_cubic;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

const PT_TO_MM: f64 = 25.4 / 72.0;
/// Gerätepunkte je Punkt: fein genug, dass Dateien, die auf ganze Gerätepunkte runden, nichts verzerren
const DEV: f64 = 100.0;
const STEPS_MAX: u64 = 30_000_000;
/// nach dieser Zeit ist Schluss; echte Dateien brauchen Bruchteile einer Sekunde (in den Tests kürzer, sie laufen mehrmals hinein)
const TIME_MAX: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 8 });
const MEM_MAX: usize = 40_000_000;
const POINTS_MAX: usize = 3_000_000;
const STACK_MAX: usize = 300_000;
const DEPTH_MAX: usize = 250;
/// so viel zählt jede neue Liste, auch eine leere
const SMALL: usize = 4;

#[derive(Debug, Default)]
pub struct Parsed {
    /// fängt wie eine PostScript-Datei an
    pub ps: bool,
    pub paths: Vec<Path>,
    pub texts: usize,
    pub images: usize,
    /// es gab noch mehr Seiten, gelesen ist die erste
    pub pages: bool,
    /// Grenze erreicht: es kann etwas fehlen
    pub cut: bool,
    /// Pfade, die eine Schnittmaske ganz oder zum Teil verdeckt
    pub clipped: usize,
}

type Mat = [f64; 6];
type Arr = Rc<RefCell<List>>;
type Dict = Rc<RefCell<Table>>;

/// Inhalt einer Liste bzw. eines Wörterbuchs. Eigene Typen nur wegen des Aufräumens: Millionen ineinander steckende Listen
/// riefen sonst beim Freigeben einander auf, bis der Stapel voll ist – und das beendet das ganze Programm
#[derive(Clone, Default)]
struct List(Vec<V>);
#[derive(Clone, Default)]
struct Table(HashMap<Key, V>);
impl std::ops::Deref for List {
    type Target = Vec<V>;
    fn deref(&self) -> &Vec<V> {
        &self.0
    }
}
impl std::ops::DerefMut for List {
    fn deref_mut(&mut self) -> &mut Vec<V> {
        &mut self.0
    }
}
impl std::ops::Deref for Table {
    type Target = HashMap<Key, V>;
    fn deref(&self) -> &HashMap<Key, V> {
        &self.0
    }
}
impl std::ops::DerefMut for Table {
    fn deref_mut(&mut self) -> &mut HashMap<Key, V> {
        &mut self.0
    }
}
impl Drop for List {
    fn drop(&mut self) {
        free(std::mem::take(&mut self.0));
    }
}
impl Drop for Table {
    fn drop(&mut self) {
        free(self.0.drain().map(|e| e.1).collect());
    }
}
/// der Reihe nach statt ineinander freigeben
fn free(mut todo: Vec<V>) {
    while let Some(v) = todo.pop() {
        match v {
            V::Arr(a, _) => {
                if let Some(a) = Rc::into_inner(a) {
                    todo.append(&mut a.into_inner().0);
                }
            }
            V::Dict(d) => {
                if let Some(d) = Rc::into_inner(d) {
                    todo.extend(d.into_inner().0.drain().map(|e| e.1));
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone)]
enum V {
    Int(i64),
    Real(f64),
    Bool(bool),
    Name(Rc<str>, bool),
    Str(Rc<RefCell<Vec<u8>>>, bool),
    Arr(Arr, bool),
    Dict(Dict),
    Op(&'static str),
    Mark,
    Null,
    Save,
    /// die Datei selbst; Some = über einen Filter gelesen (der, der am nächsten an der Datei sitzt)
    File(Option<Rc<str>>),
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Name(Rc<str>),
    Int(i64),
    Real(u64),
    Bool(bool),
    Other(usize),
}

enum E {
    Exit,
    /// Fehler oder `stop`
    Stop,
    /// Schluss: Ende, Grenze erreicht oder Seite fertig
    Quit,
}
type R<T = ()> = Result<T, E>;

#[derive(Clone)]
struct Sub {
    pts: Vec<Pt>,
    closed: bool,
}
#[derive(Clone)]
struct G {
    ctm: Mat,
    path: Rc<Vec<Sub>>,
    /// Kennung des Pfads: `gsave fill grestore stroke` malt denselben zweimal
    id: u64,
    /// aus `clippath`: der Rand des Blatts, keine Zeichnung
    edge: bool,
    white: bool,
    comps: usize,
    /// Schnittmasken, in mm
    clip: Clip,
}

struct Src {
    b: Rc<Vec<u8>>,
    pos: usize,
}

/// Befehle, die nur Werte vom Stapel nehmen
const DROP: &[(&str, usize)] = &[
    ("setlinewidth", 1), ("setlinecap", 1), ("setlinejoin", 1), ("setmiterlimit", 1), ("setflat", 1), ("setdash", 2), ("setscreen", 3), ("setcolorscreen", 12),
    ("settransfer", 1), ("setcolortransfer", 4), ("sethalftone", 1), ("setoverprint", 1), ("setstrokeadjust", 1), ("setblackgeneration", 1), ("setundercolorremoval", 1),
    ("setcolorrendering", 1), ("setpagedevice", 1), ("setsmoothness", 1), ("setpacking", 1), ("setglobal", 1), ("setcachedevice", 6), ("setcachedevice2", 10), ("setcharwidth", 2),
    ("setcachelimit", 1), ("setvmthreshold", 1), ("vmreclaim", 1), ("setuserparams", 1), ("setsystemparams", 2), ("setdistillerparams", 1), ("shfill", 1), ("print", 1), ("=", 1),
    ("==", 1), ("setfont", 1), ("selectfont", 2), ("undefinefont", 1), ("undefineresource", 2), ("closefile", 1), ("srand", 1), ("setoverprintmode", 1), ("setobjectformat", 1),
    ("flush", 0), ("pstack", 0), ("stack", 0), ("copypage", 0), ("erasepage", 0), ("flattenpath", 0), ("reversepath", 0), ("strokepath", 0),
    ("nulldevice", 0), ("echo", 1),
];
/// Text: so viele Werte, der Text ist der mit der Nummer (0 = oberster)
const TEXT: &[(&str, usize, usize)] = &[("show", 1, 0), ("ashow", 3, 0), ("widthshow", 4, 0), ("awidthshow", 6, 0), ("kshow", 2, 0), ("cshow", 2, 0), ("xshow", 2, 1), ("yshow", 2, 1), ("xyshow", 2, 1), ("glyphshow", 1, 0), ("charpath", 2, 1)];
/// Abfragen mit festen Antworten
const ASK: &[&str] = &[
    "currentlinewidth", "currentlinecap", "currentlinejoin", "currentmiterlimit", "currentflat", "currentsmoothness", "currentdash", "currentscreen", "currentcolorscreen", "currenttransfer",
    "currentcolortransfer", "currentblackgeneration", "currentundercolorremoval", "currenthalftone", "currentoverprint", "currentstrokeadjust", "currentglobal", "currentpacking",
    "currentpagedevice", "currentcolorspace", "currentcolor", "currentgray", "currentrgbcolor", "currentcmykcolor", "currenthsbcolor", "currentsystemparams", "currentuserparams",
    "currentcolorrendering", "currentdistillerparams", "languagelevel", "version", "product", "revision", "serialnumber", "vmstatus", "usertime", "realtime", "rrand", "currentfont",
    "currentcachedparams", "currentobjectformat",
];
const REST: &str = "pop exch dup copy index roll clear count mark [ ] << >> cleartomark counttomark add sub mul div idiv mod neg abs sqrt sin cos atan exp ln log round floor ceiling truncate cvi cvr rand \
eq ne gt ge lt le and or xor not bitshift true false null if ifelse for repeat loop forall exit stop stopped exec quit start countexecstack execstack \
dict def begin end load store known get put where undef currentdict length maxlength countdictstack dictstack cleardictstack \
array packedarray aload astore getinterval putinterval string cvs cvrs cvn cvx cvlit xcheck rcheck wcheck readonly executeonly noaccess type search anchorsearch token bind \
matrix currentmatrix setmatrix initmatrix defaultmatrix identmatrix concat concatmatrix invertmatrix translate scale rotate transform itransform dtransform idtransform \
gsave grestore grestoreall save restore initgraphics gstate currentgstate setgstate newpath moveto rmoveto lineto rlineto curveto rcurveto arc arcn arct arcto closepath currentpoint pathbbox clippath clip eoclip initclip pathforall \
fill eofill stroke ufill ueofill ustroke rectfill rectstroke rectclip setgray setrgbcolor setcmykcolor sethsbcolor setcolorspace setcolor setpattern makepattern showpage \
findfont scalefont makefont definefont stringwidth image imagemask colorimage currentfile filter readhexstring readstring readline read flushfile bytesavailable status eexec \
findresource resourcestatus defineresource resourceforall findencoding findcolorrendering internaldict pdfmark handleerror setcacheparams";
/// Wörterbücher, die es immer gibt
const DICTS: &[&str] = &["errordict", "$error", "statusdict", "globaldict", "FontDirectory", "GlobalFontDirectory", "SharedFontDirectory"];

fn mul(m: &Mat, n: &Mat) -> Mat {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}
fn at(m: &Mat, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}
fn inverse(m: &Mat) -> R<Mat> {
    let d = m[0] * m[3] - m[1] * m[2];
    if !d.is_finite() || d.abs() < 1e-30 {
        return Err(E::Stop);
    }
    Ok([m[3] / d, -m[1] / d, -m[2] / d, m[0] / d, (m[2] * m[5] - m[3] * m[4]) / d, (m[1] * m[4] - m[0] * m[5]) / d])
}

fn ws(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}
fn delim(b: u8) -> bool {
    ws(b) || b"/[]()<>{}%".contains(&b)
}
fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    if n.is_empty() || from >= h.len() {
        return None;
    }
    h[from..].windows(n.len()).position(|w| w == n).map(|i| i + from)
}
fn latin(b: &[u8]) -> String {
    b.iter().map(|c| *c as char).collect()
}
fn name(s: &str) -> V {
    V::Name(s.into(), false)
}
fn arr(v: Vec<V>, exec: bool) -> V {
    V::Arr(Rc::new(RefCell::new(List(v))), exec)
}
fn text(b: Vec<u8>) -> V {
    V::Str(Rc::new(RefCell::new(b)), false)
}
fn dict() -> V {
    V::Dict(Rc::default())
}

/// Zahl wie PostScript: 12, -3.5, .5, 1e3, 16#FF
fn number(t: &[u8]) -> Option<V> {
    if !t.iter().any(u8::is_ascii_digit) || t.len() > 400 {
        return None;
    }
    let s = std::str::from_utf8(t).ok()?;
    if let Some((b, d)) = s.split_once('#') {
        let base: u32 = b.parse().ok().filter(|b| (2..=36).contains(b))?;
        return i64::from_str_radix(d, base).ok().map(|v| V::Int(v as u32 as i32 as i64));
    }
    if !t.iter().all(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
        return None;
    }
    if let Ok(v) = s.parse::<i32>() {
        return Some(V::Int(v as i64));
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite()).map(V::Real)
}

impl V {
    fn num(&self) -> R<f64> {
        match self {
            V::Int(v) => Ok(*v as f64),
            V::Real(v) => Ok(*v),
            _ => Err(E::Stop),
        }
    }
    fn key(&self) -> Key {
        match self {
            V::Name(n, _) => Key::Name(n.clone()),
            V::Op(n) => Key::Name((*n).into()),
            V::Str(s, _) => Key::Name(latin(&s.borrow()).into()),
            V::Int(v) => Key::Int(*v),
            V::Real(v) if v.fract() == 0.0 && v.abs() < 1e15 => Key::Int(*v as i64),
            V::Real(v) => Key::Real(v.to_bits()),
            V::Bool(b) => Key::Bool(*b),
            V::Arr(a, _) => Key::Other(Rc::as_ptr(a) as *const u8 as usize),
            V::Dict(d) => Key::Other(Rc::as_ptr(d) as *const u8 as usize),
            V::Mark => Key::Other(1),
            V::Null => Key::Other(2),
            V::Save => Key::Other(3),
            V::File(_) => Key::Other(4),
        }
    }
    /// so viel zählt dieser Wert als Name im Wörterbuch: Zeichenketten werden dafür kopiert
    fn long(&self) -> usize {
        if let V::Str(s, _) = self { s.borrow().len() / 4 } else { 0 }
    }
    fn of_key(k: &Key) -> V {
        match k {
            Key::Name(n) => V::Name(n.clone(), false),
            Key::Int(v) => V::Int(*v),
            Key::Real(b) => V::Real(f64::from_bits(*b)),
            Key::Bool(b) => V::Bool(*b),
            Key::Other(_) => V::Null,
        }
    }
    fn kind(&self) -> &'static str {
        match self {
            V::Int(_) => "integertype",
            V::Real(_) => "realtype",
            V::Bool(_) => "booleantype",
            V::Name(..) => "nametype",
            V::Str(..) => "stringtype",
            V::Arr(..) => "arraytype",
            V::Dict(_) => "dicttype",
            V::Op(_) => "operatortype",
            V::Mark => "marktype",
            V::Null => "nulltype",
            V::Save => "savetype",
            V::File(_) => "filetype",
        }
    }
    fn shown(&self) -> String {
        match self {
            V::Int(v) => v.to_string(),
            V::Real(v) => {
                let s = crate::jsmath::js_num(*v);
                if s.contains(['.', 'e']) { s } else { format!("{s}.0") }
            }
            V::Bool(b) => b.to_string(),
            V::Name(n, _) => n.to_string(),
            V::Op(n) => n.to_string(),
            V::Str(s, _) => latin(&s.borrow()),
            _ => "--nostringval--".into(),
        }
    }
}

enum Tok {
    Val(V),
    /// schließende Klammer eines Ablaufs
    End,
}

struct Ps {
    srcs: Vec<Src>,
    st: Vec<V>,
    dicts: Vec<Dict>,
    sys: Dict,
    user: Dict,
    g: G,
    gs: Vec<(G, bool)>,
    out: Vec<Path>,
    points: usize,
    /// Punkte in `out`
    drawn: usize,
    painted: u64,
    ids: u64,
    steps: u64,
    mem: usize,
    depth: usize,
    /// so viele `stopped` sind offen: nur dort zählt ein unbekannter Befehl als Fehler
    guards: usize,
    t0: Instant,
    /// Blatt laut Kopf der Datei in Gerätepunkten
    page: Option<[f64; 4]>,
    res: Parsed,
    /// für den Test: ein Befehl steht in der Liste, wird aber nicht ausgeführt
    missing: bool,
}

impl Ps {
    fn new(src: Vec<u8>) -> Ps {
        let (sys, user): (Dict, Dict) = (Rc::default(), Rc::default());
        {
            let mut s = sys.borrow_mut();
            let all = REST.split_whitespace().chain(DROP.iter().map(|d| d.0)).chain(TEXT.iter().map(|d| d.0)).chain(ASK.iter().copied());
            s.extend(all.map(|n| (Key::Name(n.into()), V::Op(n))));
            s.extend(DICTS.iter().map(|n| (Key::Name((*n).into()), dict())));
            let none = || arr(vec![name(".notdef"); 256], false);
            s.insert(Key::Name("StandardEncoding".into()), none());
            s.insert(Key::Name("ISOLatin1Encoding".into()), none());
            s.insert(Key::Name("systemdict".into()), V::Dict(sys.clone()));
            s.insert(Key::Name("userdict".into()), V::Dict(user.clone()));
        }
        let g = G { ctm: [DEV, 0.0, 0.0, DEV, 0.0, 0.0], path: Rc::default(), id: 0, edge: false, white: false, comps: 1, clip: Clip::default() };
        Ps {
            srcs: vec![Src { b: Rc::new(src), pos: 0 }],
            st: vec![],
            dicts: vec![sys.clone(), user.clone()],
            sys,
            user,
            g,
            gs: vec![],
            out: vec![],
            points: 0,
            drawn: 0,
            painted: u64::MAX,
            ids: 0,
            steps: 0,
            mem: 0,
            depth: 0,
            guards: 0,
            t0: Instant::now(),
            page: None,
            res: Parsed::default(),
            missing: false,
        }
    }

    // -------------------------------------------------------------- lesen

    fn byte(&self, s: usize) -> Option<u8> {
        self.srcs[s].b.get(self.srcs[s].pos).copied()
    }

    /// nächstes Stück aus Quelle `s`; None = zu Ende
    fn token(&mut self, s: usize, deep: usize) -> R<Option<Tok>> {
        let b = self.srcs[s].b.clone();
        let mut i = self.srcs[s].pos;
        loop {
            match b.get(i) {
                None => {
                    self.srcs[s].pos = i;
                    return Ok(None);
                }
                Some(c) if ws(*c) || *c == 4 => i += 1,
                Some(b'%') => {
                    while i < b.len() && b[i] != b'\n' && b[i] != b'\r' {
                        i += 1;
                    }
                }
                _ => break,
            }
        }
        let v = match b[i] {
            b'(' => {
                let (v, e) = string(&b, i + 1);
                i = e;
                self.room(v.len())?;
                text(v)
            }
            b'<' if b.get(i + 1) == Some(&b'<') => {
                i += 2;
                V::Name("<<".into(), true)
            }
            b'>' if b.get(i + 1) == Some(&b'>') => {
                i += 2;
                V::Name(">>".into(), true)
            }
            b'<' if b.get(i + 1) == Some(&b'~') => {
                i = find(&b, b"~>", i).map_or(b.len(), |e| e + 2);
                text(vec![])
            }
            b'<' => {
                let e = find(&b, b">", i).unwrap_or(b.len());
                let mut h: Vec<u8> = b[i + 1..e].iter().filter_map(|c| (*c as char).to_digit(16)).map(|d| d as u8).collect();
                if h.len() % 2 == 1 {
                    h.push(0);
                }
                i = (e + 1).min(b.len());
                self.room(h.len())?;
                text(h.chunks(2).map(|c| c[0] * 16 + c[1]).collect())
            }
            b'[' | b']' => {
                i += 1;
                V::Name(if b[i - 1] == b'[' { "[" } else { "]" }.into(), true)
            }
            b'{' => {
                if deep > DEPTH_MAX {
                    return self.limit();
                }
                self.srcs[s].pos = i + 1;
                let mut list = vec![];
                loop {
                    self.step()?;
                    match self.token(s, deep + 1)? {
                        Some(Tok::Val(v)) => list.push(v),
                        Some(Tok::End) | None => break,
                    }
                }
                self.room(list.len())?;
                return Ok(Some(Tok::Val(arr(list, true))));
            }
            b'}' => {
                self.srcs[s].pos = i + 1;
                return Ok(Some(Tok::End));
            }
            b')' | b'>' => {
                self.srcs[s].pos = i + 1;
                return self.token_after(s, deep);
            }
            b'/' => {
                let now = b.get(i + 1) == Some(&b'/');
                let a = i + 1 + usize::from(now);
                i = a;
                while i < b.len() && !delim(b[i]) {
                    i += 1;
                }
                let n: Rc<str> = latin(&b[a..i]).into();
                if now {
                    self.srcs[s].pos = i;
                    let v = self.lookup(&Key::Name(n.clone())).unwrap_or(V::Name(n, true));
                    return Ok(Some(Tok::Val(v)));
                }
                V::Name(n, false)
            }
            _ => {
                let a = i;
                while i < b.len() && !delim(b[i]) {
                    i += 1;
                }
                let v = number(&b[a..i]).unwrap_or_else(|| V::Name(latin(&b[a..i]).into(), true));
                // ein Leerzeichen gehört noch zum Befehl: Daten dahinter fangen genau danach an
                if b.get(i) == Some(&b'\r') && b.get(i + 1) == Some(&b'\n') {
                    i += 2;
                } else if b.get(i).is_some_and(|c| ws(*c)) {
                    i += 1;
                }
                v
            }
        };
        self.srcs[s].pos = i;
        Ok(Some(Tok::Val(v)))
    }
    /// einzelne schließende Klammer übersprungen: weiter mit dem nächsten Stück
    fn token_after(&mut self, s: usize, deep: usize) -> R<Option<Tok>> {
        self.step()?;
        if deep > DEPTH_MAX {
            return self.limit();
        }
        self.token(s, deep + 1)
    }

    // -------------------------------------------------------------- Grenzen und Stapel

    fn limit<T>(&mut self) -> R<T> {
        self.res.cut = true;
        Err(E::Quit)
    }
    /// Ein einzelner Befehl kann Millionen Zeichen oder Punkte bewegen: darum oft auf die Uhr schauen (kostet fast nichts)
    fn step(&mut self) -> R {
        self.steps += 1;
        if self.steps > STEPS_MAX || self.st.len() > STACK_MAX || self.points.max(self.drawn) > POINTS_MAX || (self.steps % 4 == 0 && self.t0.elapsed() > TIME_MAX) {
            return self.limit();
        }
        Ok(())
    }
    fn room(&mut self, n: usize) -> R {
        self.mem = self.mem.saturating_add(n);
        if self.mem > MEM_MAX {
            return self.limit();
        }
        Ok(())
    }
    fn pop(&mut self) -> R<V> {
        self.st.pop().ok_or(E::Stop)
    }
    fn n(&mut self) -> R<f64> {
        self.pop()?.num()
    }
    fn int(&mut self) -> R<i64> {
        match self.pop()? {
            V::Int(v) => Ok(v),
            V::Real(v) if v.fract() == 0.0 && v.abs() < 1e15 => Ok(v as i64),
            _ => Err(E::Stop),
        }
    }
    /// Anzahl für einen neuen Speicher
    fn size(&mut self) -> R<usize> {
        let n = self.int()?;
        if n < 0 {
            return Err(E::Stop);
        }
        let n = n as usize;
        self.room(n.saturating_add(SMALL))?;
        Ok(n)
    }
    fn nums<const N: usize>(&mut self) -> R<[f64; N]> {
        let mut o = [0.0; N];
        for i in (0..N).rev() {
            o[i] = self.n()?;
        }
        Ok(o)
    }
    fn array(&mut self) -> R<Arr> {
        match self.pop()? {
            V::Arr(a, _) => Ok(a),
            _ => Err(E::Stop),
        }
    }
    fn a_dict(&mut self) -> R<Dict> {
        match self.pop()? {
            V::Dict(d) => Ok(d),
            _ => Err(E::Stop),
        }
    }
    fn bytes(&mut self) -> R<Vec<u8>> {
        match self.pop()? {
            V::Str(s, _) => Ok(s.borrow().clone()),
            _ => Err(E::Stop),
        }
    }
    fn mat_of(a: &Arr) -> R<Mat> {
        let a = a.borrow();
        if a.len() < 6 {
            return Err(E::Stop);
        }
        let mut m = [0.0; 6];
        for (i, v) in a.iter().take(6).enumerate() {
            m[i] = v.num()?;
        }
        Ok(m)
    }
    fn put_mat(&mut self, a: Arr, m: Mat) {
        a.borrow_mut().0 = m.iter().map(|v| V::Real(*v)).collect();
        self.st.push(V::Arr(a, false));
    }
    fn top_is_array(&self) -> bool {
        matches!(self.st.last(), Some(V::Arr(..)))
    }
    fn lookup(&self, k: &Key) -> Option<V> {
        self.dicts.iter().rev().find_map(|d| d.borrow().get(k).cloned())
    }

    // -------------------------------------------------------------- ausführen

    fn run_src(&mut self, s: usize) -> R {
        loop {
            self.step()?;
            match self.token(s, 0)? {
                None => return Ok(()),
                Some(Tok::End) => {}
                Some(Tok::Val(v @ V::Arr(..))) => self.st.push(v),
                Some(Tok::Val(v)) => match self.exec(v) {
                    // ganz außen: der Rest der Datei geht weiter
                    Err(E::Stop | E::Exit) if s == 0 && self.guards == 0 && self.depth == 0 => self.st.clear(),
                    r => r?,
                },
            }
        }
    }

    fn run_proc(&mut self, a: &Arr) -> R {
        if self.depth >= DEPTH_MAX {
            return self.limit();
        }
        self.depth += 1;
        let mut i = 0;
        let r = loop {
            let Some(v) = a.borrow().get(i).cloned() else { break Ok(()) };
            i += 1;
            if let Err(e) = self.step() {
                break Err(e);
            }
            // ein Ablauf im Ablauf ist ein Wert, kein Aufruf
            let r = if let V::Arr(..) = v {
                self.st.push(v);
                Ok(())
            } else {
                self.exec(v)
            };
            if r.is_err() {
                break r;
            }
        };
        self.depth -= 1;
        r
    }

    fn exec(&mut self, v: V) -> R {
        match v {
            V::Name(n, true) => match self.lookup(&Key::Name(n.clone())) {
                Some(V::Arr(a, true)) => self.run_proc(&a),
                Some(V::Name(m, true)) if m == n => Err(E::Stop),
                Some(v @ (V::Name(_, true) | V::Str(_, true))) => {
                    if self.depth >= DEPTH_MAX {
                        return self.limit();
                    }
                    self.depth += 1;
                    let r = self.exec(v);
                    self.depth -= 1;
                    r
                }
                Some(V::Op(o)) => self.op(o),
                Some(v) => {
                    self.st.push(v);
                    Ok(())
                }
                None => self.unknown(&n),
            },
            V::Op(o) => self.op(o),
            V::Arr(a, true) => self.run_proc(&a),
            V::Str(s, true) => {
                if self.depth >= DEPTH_MAX {
                    return self.limit();
                }
                self.room(s.borrow().len() / 16)?;
                self.depth += 1;
                self.srcs.push(Src { b: Rc::new(s.borrow().clone()), pos: 0 });
                let r = self.run_src(self.srcs.len() - 1);
                self.srcs.pop();
                self.depth -= 1;
                r
            }
            V::Null => Ok(()),
            v => {
                self.st.push(v);
                Ok(())
            }
        }
    }

    /// Kurzbefehle, deren Vorspann in der Datei fehlt (alte .ai-Dateien, manche EPS aus Illustrator und Freehand)
    fn unknown(&mut self, n: &str) -> R {
        if self.guards > 0 {
            return Err(E::Stop);
        }
        match n {
            "m" | "mo" | "M" => self.op("moveto"),
            "l" | "L" | "li" => self.op("lineto"),
            "c" | "C" | "cv" => self.op("curveto"),
            "v" | "V" => {
                let [a, b, c, d] = self.nums()?;
                let (x, y) = self.here()?;
                self.curve([x, y, a, b, c, d])
            }
            "y" | "Y" => {
                let [a, b, c, d] = self.nums()?;
                self.curve([a, b, c, d, c, d])
            }
            "h" | "cp" | "Z" | "z" => self.op("closepath"),
            "re" => {
                let r = self.nums()?;
                self.rect(r)
            }
            "q" => self.op("gsave"),
            "Q" => self.op("grestore"),
            "cm" => {
                let m = self.nums()?;
                self.g.ctm = mul(&self.g.ctm, &m);
                Ok(())
            }
            "N" | "n" => self.op("newpath"),
            "F" | "f" | "ef" | "B" | "b" => self.op("fill"),
            "S" | "@" => self.op("stroke"),
            "s" => {
                self.op("closepath")?;
                self.op("stroke")
            }
            _ => Ok(()),
        }
    }

    // -------------------------------------------------------------- Pfad

    fn new_id(&mut self) {
        self.ids += 1;
        self.g.id = self.ids;
        self.g.edge = false;
    }
    fn dev(&self, x: f64, y: f64) -> R<Pt> {
        let (x, y) = at(&self.g.ctm, x, y);
        if x.is_finite() && y.is_finite() && x.abs() < 1e12 && y.abs() < 1e12 {
            Ok(Pt { x, y })
        } else {
            Err(E::Stop)
        }
    }
    /// jetziger Punkt in Gerätepunkten: Ende des letzten Stücks, nach `closepath` sein Anfang
    fn here_dev(&self) -> R<Pt> {
        let s = self.g.path.last().ok_or(E::Stop)?;
        let p = if s.closed { s.pts.first() } else { s.pts.last() };
        p.map(|p| Pt { x: p.x, y: p.y }).ok_or(E::Stop)
    }
    fn here(&self) -> R<(f64, f64)> {
        let p = self.here_dev()?;
        Ok(at(&inverse(&self.g.ctm)?, p.x, p.y))
    }
    /// Vor dem Ändern: Teilt sich der Pfad seinen Speicher mit einem von `gsave`, wird er gleich kopiert – das zählt mit
    fn own_path(&mut self) -> R {
        if Rc::strong_count(&self.g.path) > 1 {
            self.room(self.g.path.iter().map(|s| s.pts.len() + 1).sum())?;
        }
        Ok(())
    }
    fn move_to(&mut self, x: f64, y: f64) -> R {
        let p = self.dev(x, y)?;
        self.own_path()?;
        self.new_id();
        let path = Rc::make_mut(&mut self.g.path);
        // mehrere `moveto` hintereinander: nur das letzte zählt
        if path.last().is_some_and(|s| s.pts.len() == 1 && !s.closed) {
            path.pop();
        }
        path.push(Sub { pts: vec![p], closed: false });
        Ok(())
    }
    /// Punkte anhängen; nach `closepath` fängt am Anfang des Stücks ein neues an
    fn extend(&mut self, new: Vec<Pt>) -> R {
        let from = self.here_dev()?;
        self.own_path()?;
        self.new_id();
        self.points += new.len();
        let path = Rc::make_mut(&mut self.g.path);
        if path.last().is_none_or(|s| s.closed) {
            path.push(Sub { pts: vec![from], closed: false });
        }
        if let Some(s) = path.last_mut() {
            s.pts.extend(new);
        }
        Ok(())
    }
    fn line(&mut self, x: f64, y: f64) -> R {
        let p = self.dev(x, y)?;
        self.extend(vec![p])
    }
    fn curve(&mut self, c: [f64; 6]) -> R {
        let a = self.here_dev()?;
        let (p, q, r) = (self.dev(c[0], c[1])?, self.dev(c[2], c[3])?, self.dev(c[4], c[5])?);
        let pts = flatten_cubic(a, p, q, r, CURVE_TOL * DEV / PT_TO_MM);
        self.extend(pts)
    }
    fn arc(&mut self, x: f64, y: f64, r: f64, a: f64, b: f64, ccw: bool) -> R {
        let mut b = b;
        if !(a.is_finite() && b.is_finite() && a.abs() < 1e7 && b.abs() < 1e7) {
            return Err(E::Stop);
        }
        if ccw && b < a {
            b += ((a - b) / 360.0).ceil() * 360.0;
        }
        if !ccw && b > a {
            b -= ((b - a) / 360.0).ceil() * 360.0;
        }
        // mehr als zwei volle Kreise übereinander braucht niemand
        let b = b.clamp(a - 720.0, a + 720.0);
        let p = |t: f64| (x + r * t.to_radians().cos(), y + r * t.to_radians().sin());
        let (sx, sy) = p(a);
        if self.g.path.is_empty() { self.move_to(sx, sy)? } else { self.line(sx, sy)? }
        let n = ((b - a).abs() / 90.0).ceil().max(1.0);
        let d = (b - a) / n;
        // Länge der Griffe für ein Stück von d Grad
        let k = 4.0 / 3.0 * (d.to_radians() / 4.0).tan() * r;
        for i in 0..n as usize {
            let (t0, t1) = (a + d * i as f64, a + d * (i + 1) as f64);
            let ((ax, ay), (bx, by)) = (p(t0), p(t1));
            let (s0, c0) = t0.to_radians().sin_cos();
            let (s1, c1) = t1.to_radians().sin_cos();
            self.curve([ax - k * s0, ay + k * c0, bx + k * s1, by - k * c1, bx, by])?;
        }
        Ok(())
    }
    /// Ecke mit Radius (`arct`, `arcto`): gibt die zwei Berührpunkte zurück
    fn arc_tangent(&mut self, [x1, y1, x2, y2, r]: [f64; 5]) -> R<[f64; 4]> {
        let (x0, y0) = self.here()?;
        let (ax, ay, bx, by) = (x0 - x1, y0 - y1, x2 - x1, y2 - y1);
        let (la, lb) = (ax.hypot(ay), bx.hypot(by));
        let cross = ax * by - ay * bx;
        if la < 1e-9 || lb < 1e-9 || cross.abs() < 1e-9 * la * lb || r.abs() < 1e-12 {
            self.line(x1, y1)?;
            return Ok([x1, y1, x1, y1]);
        }
        let half = ((ax * bx + ay * by) / (la * lb)).clamp(-1.0, 1.0).acos() / 2.0;
        let t = r / half.tan();
        let (px, py, qx, qy) = (x1 + ax / la * t, y1 + ay / la * t, x1 + bx / lb * t, y1 + by / lb * t);
        let h = r / half.sin();
        let (mx, my) = (ax / la + bx / lb, ay / la + by / lb);
        let l = mx.hypot(my).max(1e-12);
        let (cx, cy) = (x1 + mx / l * h, y1 + my / l * h);
        let deg = |x: f64, y: f64| (y - cy).atan2(x - cx).to_degrees();
        self.line(px, py)?;
        self.arc(cx, cy, r, deg(px, py), deg(qx, qy), cross < 0.0)?;
        Ok([px, py, qx, qy])
    }
    fn close(&mut self) -> R {
        self.own_path()?;
        self.new_id();
        if let Some(s) = Rc::make_mut(&mut self.g.path).last_mut() {
            s.closed = true;
        }
        Ok(())
    }
    fn rect(&mut self, [x, y, w, h]: [f64; 4]) -> R {
        self.move_to(x, y)?;
        self.line(x + w, y)?;
        self.line(x + w, y + h)?;
        self.line(x, y + h)?;
        self.close()
    }
    /// Pfad malen: jedes Stück mit wenigstens einer Strecke kommt heraus
    fn paint(&mut self, fill: bool) {
        let path = std::mem::take(&mut self.g.path);
        let (id, edge) = (self.g.id, self.g.edge);
        self.new_id();
        if edge || id == self.painted {
            return;
        }
        // weißes Rechteck über das ganze Blatt: der Hintergrund, keine Zeichnung
        if fill && self.g.white && path.len() == 1 && self.covers(&path[0]) {
            return;
        }
        self.painted = id;
        let seen = self.seen(&path, fill);
        for s in seen.as_ref().unwrap_or(&path).iter() {
            let mut pts: Vec<Pt> = s.pts.iter().map(|p| Pt { x: p.x, y: p.y }).collect();
            // gefüllt heißt immer geschlossen
            let mut closed = s.closed || (fill && pts.len() > 2);
            let near = |a: &Pt, b: &Pt| (a.x - b.x).hypot(a.y - b.y) < 1e-4 * DEV;
            if pts.len() > 3 && near(&pts[0], &pts[pts.len() - 1]) {
                pts.pop();
                closed = true;
            }
            pts.dedup_by(|b, a| near(a, b));
            if pts.len() >= 2 {
                closed &= pts.len() > 2;
                self.drawn += pts.len();
                self.out.push(Path { pts, closed });
            }
        }
    }
    /// Pfad als Schnittmaske. Der Rand des Blatts ist keine, und ohne Pfad auch nicht (Buchstaben als Maske liest das hier nicht)
    fn mask(&mut self, even_odd: bool) {
        if !self.g.edge && self.g.path.iter().any(|s| s.pts.len() > 1) {
            let k = PT_TO_MM / DEV;
            let rings: Vec<Vec<Pt>> = self.g.path.iter().map(|s| s.pts.iter().map(|p| Pt { x: p.x * k, y: p.y * k }).collect()).collect();
            self.g.clip = self.g.clip.and(&rings, even_odd);
        }
    }
    /// was die Masken vom Pfad zeigen; None = alles
    fn seen(&mut self, path: &[Sub], fill: bool) -> Option<Rc<Vec<Sub>>> {
        if self.g.clip.is_none() {
            return None;
        }
        let k = PT_TO_MM / DEV;
        let mm: Vec<(Vec<Pt>, bool)> = path.iter().map(|s| (s.pts.iter().map(|p| Pt { x: p.x * k, y: p.y * k }).collect(), s.closed)).collect();
        let cut = self.g.clip.cut(&mm, if fill { Paint::Fill(false) } else { Paint::Line })?;
        self.res.clipped += 1;
        Some(Rc::new(cut.into_iter().map(|(pts, closed)| Sub { pts: pts.iter().map(|p| Pt { x: p.x / k, y: p.y / k }).collect(), closed }).collect()))
    }
    fn covers(&self, s: &Sub) -> bool {
        let Some(p) = self.page else { return false };
        let corners = s.pts.iter().all(|q| {
            let near = |v: f64, a: f64| (v - a).abs() < 2.0 * DEV;
            (near(q.x, p[0]) || near(q.x, p[2]) || q.x < p[0] || q.x > p[2]) && (near(q.y, p[1]) || near(q.y, p[3]) || q.y < p[1] || q.y > p[3])
        });
        let b = bounds(&s.pts);
        corners && s.pts.len() <= 5 && b[0] < p[0] + 2.0 * DEV && b[1] < p[1] + 2.0 * DEV && b[2] > p[2] - 2.0 * DEV && b[3] > p[3] - 2.0 * DEV
    }

    // -------------------------------------------------------------- Daten in der Datei

    fn skip_to(&mut self, end: &[u8], keep: bool) -> R {
        let s = &mut self.srcs[0];
        match find(&s.b, end, s.pos) {
            Some(i) => {
                s.pos = if keep { i } else { i + end.len() };
                Ok(())
            }
            None => self.limit(),
        }
    }
    /// Bilddaten hinter dem Befehl überspringen
    fn skip_filter(&mut self, f: &str) -> R {
        match f {
            "ASCII85Decode" => self.skip_to(b"~>", false),
            "ASCIIHexDecode" => self.skip_to(b">", false),
            _ => {
                let (b, p) = (self.srcs[0].b.clone(), self.srcs[0].pos);
                let ends: [&[u8]; 4] = [b"%%EndData", b"%%EndBinary", b"\ngrestore", b"\n%%"];
                match ends.iter().filter_map(|e| find(&b, e, p)).min() {
                    Some(i) => {
                        self.srcs[0].pos = i;
                        Ok(())
                    }
                    None => self.limit(),
                }
            }
        }
    }
    fn image(&mut self, op: &str) -> R {
        self.res.images += 1;
        let (mut comps, mut multi) = (1, false);
        if op == "colorimage" {
            comps = self.int()?.clamp(1, 4) as usize;
            multi = matches!(self.pop()?, V::Bool(true));
        }
        let (w, h, bits, mut src);
        if let Some(V::Dict(d)) = self.st.last().cloned() {
            self.st.pop();
            let n = |k: &str| d.borrow().get(&Key::Name(k.into())).and_then(|v| v.num().ok()).unwrap_or(0.0);
            (w, h) = (n("Width"), n("Height"));
            bits = if op == "imagemask" { 1.0 } else { n("BitsPerComponent") };
            comps = self.g.comps;
            src = vec![d.borrow().get(&Key::Name("DataSource".into())).cloned().ok_or(E::Stop)?];
            if let V::Arr(a, false) = &src[0] {
                let list = a.borrow().0.clone();
                (src, multi) = (list, true);
            }
        } else {
            src = vec![];
            for _ in 0..if multi { comps } else { 1 } {
                src.push(self.pop()?);
            }
            self.pop()?;
            let b = self.pop()?;
            bits = if op == "imagemask" { 1.0 } else { b.num()? };
            [w, h] = self.nums()?;
        }
        if let Some(V::File(f)) = src.first() {
            return match f.clone() {
                Some(f) => self.skip_filter(&f),
                None => self.skip_filter(""),
            };
        }
        let per = if multi { 1 } else { comps } as f64;
        let need = ((w * bits * per / 8.0).ceil() * h).clamp(0.0, 1e9);
        for s in src.into_iter().rev() {
            let V::Arr(p, _) = s else { continue };
            let mut got = 0.0;
            while got < need {
                self.step()?;
                self.run_proc(&p)?;
                let n = self.bytes()?.len();
                if n == 0 {
                    break;
                }
                got += n as f64;
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------- Befehle

    fn truth(&mut self, f: impl Fn(std::cmp::Ordering) -> bool) -> R {
        let (b, a) = (self.pop()?, self.pop()?);
        let o = match (&a, &b) {
            (V::Str(a, _), V::Str(b, _)) => a.borrow().cmp(&b.borrow()),
            _ => a.num()?.partial_cmp(&b.num()?).ok_or(E::Stop)?,
        };
        self.st.push(V::Bool(f(o)));
        Ok(())
    }
    fn math(&mut self, f: impl Fn(f64) -> f64) -> R {
        let v = f(self.n()?);
        if !v.is_finite() {
            return Err(E::Stop);
        }
        self.st.push(V::Real(v));
        Ok(())
    }
    /// ganze Zahl bleibt eine
    fn whole(&mut self, f: impl Fn(f64) -> f64) -> R {
        match self.pop()? {
            V::Int(v) => self.st.push(V::Int(f(v as f64) as i64)),
            V::Real(v) => self.st.push(V::Real(f(v))),
            _ => return Err(E::Stop),
        }
        Ok(())
    }
    fn two(&mut self, f: impl Fn(f64, f64) -> f64) -> R {
        let (b, a) = (self.pop()?, self.pop()?);
        let v = f(a.num()?, b.num()?);
        let ints = matches!((&a, &b), (V::Int(_), V::Int(_)));
        self.st.push(if ints && v.abs() <= i32::MAX as f64 { V::Int(v as i64) } else if v.is_finite() { V::Real(v) } else { return Err(E::Stop) });
        Ok(())
    }
    fn bits(&mut self, i: impl Fn(i64, i64) -> i64, b: impl Fn(bool, bool) -> bool) -> R {
        let v = match (self.pop()?, self.pop()?) {
            (V::Int(y), V::Int(x)) => V::Int(i(x, y)),
            (V::Bool(y), V::Bool(x)) => V::Bool(b(x, y)),
            _ => return Err(E::Stop),
        };
        self.st.push(v);
        Ok(())
    }
    fn mark_at(&self) -> R<usize> {
        self.st.iter().rposition(|v| matches!(v, V::Mark)).ok_or(E::Stop)
    }
    /// Punkt oder Richtung umrechnen, mit eigener Matrix oder der jetzigen
    fn convert(&mut self, back: bool, delta: bool) -> R {
        let mut m = if self.top_is_array() { Self::mat_of(&self.array()?)? } else { self.g.ctm };
        if back {
            m = inverse(&m)?;
        }
        if delta {
            (m[4], m[5]) = (0.0, 0.0);
        }
        let [x, y] = self.nums()?;
        let (x, y) = at(&m, x, y);
        self.st.extend([V::Real(x), V::Real(y)]);
        Ok(())
    }
    /// verschieben, strecken, drehen: das Blatt oder eine mitgegebene Matrix
    fn turn(&mut self, m: impl Fn(&mut Self) -> R<Mat>) -> R {
        let own = if self.top_is_array() { Some(self.array()?) } else { None };
        let m = m(self)?;
        match own {
            Some(a) => self.put_mat(a, m),
            None => self.g.ctm = mul(&self.g.ctm, &m),
        }
        Ok(())
    }
    fn same(a: &V, b: &V) -> bool {
        match (a, b) {
            (V::Int(_) | V::Real(_), V::Int(_) | V::Real(_)) => a.num().ok() == b.num().ok(),
            _ => a.key() == b.key(),
        }
    }
    fn for_loop(&mut self, r: R) -> R<bool> {
        match r {
            Ok(()) => Ok(true),
            Err(E::Exit) => Ok(false),
            Err(e) => Err(e),
        }
    }
    fn restore(&mut self, all: bool) {
        // `grestore` holt den letzten Stand; einer von `save` bleibt dabei liegen
        while let Some((g, save)) = self.gs.last().cloned() {
            self.g = g;
            if save {
                return;
            }
            self.gs.pop();
            if !all {
                return;
            }
        }
    }

    fn op(&mut self, o: &'static str) -> R {
        if let Some((_, n)) = DROP.iter().find(|d| d.0 == o) {
            for _ in 0..*n {
                self.pop()?;
            }
            return Ok(());
        }
        if let Some((_, n, which)) = TEXT.iter().find(|d| d.0 == o) {
            for i in 0..*n {
                let v = self.pop()?;
                if i == *which {
                    let empty = matches!(&v, V::Str(s, _) if s.borrow().iter().all(|c| ws(*c)));
                    self.res.texts += usize::from(!empty);
                }
            }
            return Ok(());
        }
        if ASK.contains(&o) {
            self.ask(o);
            return Ok(());
        }
        match o {
            "pop" => drop(self.pop()?),
            "exch" => {
                let (b, a) = (self.pop()?, self.pop()?);
                self.st.extend([b, a]);
            }
            "dup" => {
                let v = self.st.last().cloned().ok_or(E::Stop)?;
                self.st.push(v);
            }
            "copy" => match self.pop()? {
                V::Int(n) => {
                    let n = usize::try_from(n).ok().filter(|n| *n <= self.st.len()).ok_or(E::Stop)?;
                    if self.st.len() + n > STACK_MAX {
                        return self.limit();
                    }
                    self.st.extend_from_within(self.st.len() - n..);
                }
                V::Arr(to, x) => {
                    let from = self.array()?.borrow().clone();
                    let mut t = to.borrow_mut();
                    if from.len() > t.len() {
                        return Err(E::Stop);
                    }
                    t[..from.len()].clone_from_slice(&from);
                    drop(t);
                    self.st.push(V::Arr(to, x));
                }
                V::Str(to, x) => {
                    let from = self.bytes()?;
                    if from.len() > to.borrow().len() {
                        return Err(E::Stop);
                    }
                    to.borrow_mut()[..from.len()].copy_from_slice(&from);
                    self.st.push(V::Str(to, x));
                }
                V::Dict(to) => {
                    let from = self.a_dict()?;
                    self.room(from.borrow().len())?;
                    let from = from.borrow().0.clone();
                    to.borrow_mut().extend(from);
                    self.st.push(V::Dict(to));
                }
                _ => return Err(E::Stop),
            },
            "index" => {
                let n = usize::try_from(self.int()?).map_err(|_| E::Stop)?;
                let i = self.st.len().checked_sub(n + 1).ok_or(E::Stop)?;
                self.st.push(self.st[i].clone());
            }
            "roll" => {
                let (j, n) = (self.int()?, self.int()?);
                let n = usize::try_from(n).ok().filter(|n| *n <= self.st.len()).ok_or(E::Stop)?;
                if n > 0 {
                    let at = self.st.len() - n;
                    self.st[at..].rotate_right(j.rem_euclid(n as i64) as usize);
                }
            }
            "clear" => self.st.clear(),
            "count" => self.st.push(V::Int(self.st.len() as i64)),
            "mark" | "[" | "<<" => self.st.push(V::Mark),
            "]" => {
                let i = self.mark_at()?;
                let v = self.st.split_off(i + 1);
                self.st.pop();
                self.room(v.len() + SMALL)?;
                self.st.push(arr(v, false));
            }
            ">>" => {
                let i = self.mark_at()?;
                let v = self.st.split_off(i + 1);
                self.st.pop();
                self.room(v.len() + SMALL)?;
                let d: HashMap<Key, V> = v.chunks_exact(2).map(|c| (c[0].key(), c[1].clone())).collect();
                self.st.push(V::Dict(Rc::new(RefCell::new(Table(d)))));
            }
            "cleartomark" | "pdfmark" | "setcacheparams" => {
                let i = self.mark_at()?;
                self.st.truncate(i);
            }
            "counttomark" => {
                let i = self.mark_at()?;
                self.st.push(V::Int((self.st.len() - i - 1) as i64));
            }
            "add" => self.two(|a, b| a + b)?,
            "sub" => self.two(|a, b| a - b)?,
            "mul" => self.two(|a, b| a * b)?,
            "div" => {
                let [a, b] = self.nums()?;
                if b == 0.0 {
                    return Err(E::Stop);
                }
                self.st.push(V::Real(a / b));
            }
            "idiv" | "mod" => {
                let (b, a) = (self.int()?, self.int()?);
                let v = if o == "idiv" { a.checked_div(b) } else { a.checked_rem(b) };
                self.st.push(V::Int(v.ok_or(E::Stop)?));
            }
            "neg" => self.whole(|a| -a)?,
            "abs" => self.whole(f64::abs)?,
            "round" => self.whole(|a| (a + 0.5).floor())?,
            "floor" => self.whole(f64::floor)?,
            "ceiling" => self.whole(f64::ceil)?,
            "truncate" => self.whole(f64::trunc)?,
            "sqrt" => self.math(f64::sqrt)?,
            "sin" => self.math(|a| a.to_radians().sin())?,
            "cos" => self.math(|a| a.to_radians().cos())?,
            "ln" => self.math(f64::ln)?,
            "log" => self.math(f64::log10)?,
            "atan" => {
                let [a, b] = self.nums()?;
                self.st.push(V::Real(a.atan2(b).to_degrees().rem_euclid(360.0)));
            }
            "exp" => {
                let [a, b] = self.nums()?;
                self.st.push(V::Real(a.powf(b)));
                self.math(|v| v)?;
            }
            "cvi" | "cvr" => {
                let v = match self.pop()? {
                    V::Str(s, _) => number(latin(&s.borrow()).trim().as_bytes()).ok_or(E::Stop)?.num()?,
                    v => v.num()?,
                };
                self.st.push(if o == "cvi" { V::Int(v.trunc().clamp(-2147483648.0, 2147483647.0) as i64) } else { V::Real(v) });
            }
            // immer dieselbe Zahl: eine Datei soll zweimal gelesen gleich aussehen
            "rand" => self.st.push(V::Int(1804289383)),
            "eq" | "ne" => {
                let (b, a) = (self.pop()?, self.pop()?);
                self.st.push(V::Bool(Self::same(&a, &b) == (o == "eq")));
            }
            "gt" => self.truth(|o| o.is_gt())?,
            "ge" => self.truth(|o| o.is_ge())?,
            "lt" => self.truth(|o| o.is_lt())?,
            "le" => self.truth(|o| o.is_le())?,
            "and" => self.bits(|a, b| a & b, |a, b| a && b)?,
            "or" => self.bits(|a, b| a | b, |a, b| a || b)?,
            "xor" => self.bits(|a, b| a ^ b, |a, b| a != b)?,
            "not" => {
                let v = match self.pop()? {
                    V::Bool(b) => V::Bool(!b),
                    V::Int(i) => V::Int(!i),
                    _ => return Err(E::Stop),
                };
                self.st.push(v);
            }
            "bitshift" => {
                let (s, v) = (self.int()?.clamp(-31, 31), self.int()? as i32 as u32);
                self.st.push(V::Int((if s >= 0 { v << s } else { v >> -s }) as i32 as i64));
            }
            "true" | "false" => self.st.push(V::Bool(o == "true")),
            "null" => self.st.push(V::Null),
            "if" => {
                let (p, V::Bool(c)) = (self.pop()?, self.pop()?) else { return Err(E::Stop) };
                if c {
                    self.exec(p)?;
                }
            }
            "ifelse" => {
                let (b, a, V::Bool(c)) = (self.pop()?, self.pop()?, self.pop()?) else { return Err(E::Stop) };
                self.exec(if c { a } else { b })?;
            }
            "for" => {
                let p = self.pop()?;
                let (end, by, from) = (self.pop()?, self.pop()?, self.pop()?);
                let whole = matches!((&by, &from), (V::Int(_), V::Int(_)));
                let (end, by, mut v) = (end.num()?, by.num()?, from.num()?);
                while if by >= 0.0 { v <= end } else { v >= end } {
                    self.step()?;
                    self.st.push(if whole { V::Int(v as i64) } else { V::Real(v) });
                    let r = self.exec(p.clone());
                    if !self.for_loop(r)? {
                        break;
                    }
                    v += by;
                }
            }
            "repeat" => {
                let p = self.pop()?;
                for _ in 0..self.int()?.max(0) {
                    self.step()?;
                    let r = self.exec(p.clone());
                    if !self.for_loop(r)? {
                        break;
                    }
                }
            }
            "loop" => {
                let p = self.pop()?;
                loop {
                    self.step()?;
                    let r = self.exec(p.clone());
                    if !self.for_loop(r)? {
                        break;
                    }
                }
            }
            "forall" => {
                let p = self.pop()?;
                // gezählt wird vor dem Kopieren; ein Wörterbuch gibt je Runde zwei Werte (Name und Inhalt)
                let (list, per): (Vec<V>, usize) = match self.pop()? {
                    V::Arr(a, _) => {
                        self.room(a.borrow().len())?;
                        let l = a.borrow().0.clone();
                        (l, 1)
                    }
                    V::Str(s, _) => {
                        self.room(s.borrow().len())?;
                        let l = s.borrow().iter().map(|c| V::Int(*c as i64)).collect();
                        (l, 1)
                    }
                    V::Dict(d) => {
                        self.room(d.borrow().len())?;
                        // feste Reihenfolge, damit dieselbe Datei immer dasselbe ergibt
                        let mut l: Vec<(String, [V; 2])> = d.borrow().iter().map(|(k, v)| (V::of_key(k).shown(), [V::of_key(k), v.clone()])).collect();
                        l.sort_by(|a, b| a.0.cmp(&b.0));
                        (l.into_iter().flat_map(|x| x.1).collect(), 2)
                    }
                    _ => return Err(E::Stop),
                };
                for v in list.chunks_exact(per) {
                    self.step()?;
                    self.st.extend_from_slice(v);
                    let r = self.exec(p.clone());
                    if !self.for_loop(r)? {
                        break;
                    }
                }
            }
            "exit" => return Err(E::Exit),
            "stop" => return Err(E::Stop),
            "quit" => return Err(E::Quit),
            "stopped" => {
                let p = self.pop()?;
                self.guards += 1;
                let (depth, srcs) = (self.depth, self.srcs.len());
                let r = self.exec(p);
                self.guards -= 1;
                match r {
                    Ok(()) => self.st.push(V::Bool(false)),
                    Err(E::Stop | E::Exit) => {
                        self.depth = depth;
                        self.srcs.truncate(srcs);
                        self.st.push(V::Bool(true));
                    }
                    Err(E::Quit) => return Err(E::Quit),
                }
            }
            "exec" => {
                let v = self.pop()?;
                match v {
                    // der Rest der Datei läuft ohnehin weiter
                    V::File(None) => {}
                    V::File(Some(f)) => self.skip_filter(&f)?,
                    v => self.exec(v)?,
                }
            }
            "start" | "handleerror" => {}
            "countexecstack" => self.st.push(V::Int(self.depth as i64)),
            "execstack" | "dictstack" => {}
            "dict" => {
                self.size()?;
                self.st.push(dict());
            }
            "def" => {
                let (v, k) = (self.pop()?, self.pop()?);
                self.room(1 + k.long())?;
                self.dicts[self.dicts.len() - 1].borrow_mut().insert(k.key(), v);
            }
            "begin" => {
                let d = self.a_dict()?;
                if self.dicts.len() > 2000 {
                    return self.limit();
                }
                self.dicts.push(d);
            }
            "end" => {
                if self.dicts.len() <= 2 {
                    return Err(E::Stop);
                }
                self.dicts.pop();
            }
            "cleardictstack" => self.dicts.truncate(2),
            "countdictstack" => self.st.push(V::Int(self.dicts.len() as i64)),
            "currentdict" => self.st.push(V::Dict(self.dicts[self.dicts.len() - 1].clone())),
            "load" => {
                let k = self.pop()?.key();
                let v = self.lookup(&k).ok_or(E::Stop)?;
                self.st.push(v);
            }
            "store" => {
                let (v, k) = (self.pop()?, self.pop()?);
                self.room(1 + k.long())?;
                let k = k.key();
                let d = self.dicts.iter().rev().find(|d| d.borrow().contains_key(&k)).unwrap_or(&self.dicts[self.dicts.len() - 1]).clone();
                d.borrow_mut().insert(k, v);
            }
            "known" => {
                let (k, d) = (self.pop()?.key(), self.a_dict()?);
                self.st.push(V::Bool(d.borrow().contains_key(&k)));
            }
            "where" => {
                let k = self.pop()?.key();
                match self.dicts.iter().rev().find(|d| d.borrow().contains_key(&k)).cloned() {
                    Some(d) => self.st.extend([V::Dict(d), V::Bool(true)]),
                    None => self.st.push(V::Bool(false)),
                }
            }
            "undef" => {
                let (k, d) = (self.pop()?.key(), self.a_dict()?);
                d.borrow_mut().remove(&k);
            }
            "length" | "maxlength" => {
                let n = match self.pop()? {
                    V::Arr(a, _) => a.borrow().len(),
                    V::Str(s, _) => s.borrow().len(),
                    V::Dict(d) => d.borrow().len() + if o == "maxlength" { 100 } else { 0 },
                    V::Name(n, _) => n.chars().count(),
                    _ => return Err(E::Stop),
                };
                self.st.push(V::Int(n as i64));
            }
            "get" => {
                let (k, c) = (self.pop()?, self.pop()?);
                let i = || k.num().ok().filter(|v| *v >= 0.0).map(|v| v as usize).ok_or(E::Stop);
                let v = match &c {
                    V::Arr(a, _) => a.borrow().get(i()?).cloned(),
                    V::Str(s, _) => s.borrow().get(i()?).map(|c| V::Int(*c as i64)),
                    V::Dict(d) => d.borrow().get(&k.key()).cloned(),
                    _ => None,
                };
                self.st.push(v.ok_or(E::Stop)?);
            }
            "put" => {
                let (v, k, c) = (self.pop()?, self.pop()?, self.pop()?);
                let i = || k.num().ok().filter(|v| *v >= 0.0).map(|v| v as usize).ok_or(E::Stop);
                match &c {
                    V::Arr(a, _) => *a.borrow_mut().get_mut(i()?).ok_or(E::Stop)? = v,
                    V::Str(s, _) => *s.borrow_mut().get_mut(i()?).ok_or(E::Stop)? = v.num()? as u8,
                    V::Dict(d) => {
                        self.room(1 + k.long())?;
                        d.borrow_mut().insert(k.key(), v);
                    }
                    _ => return Err(E::Stop),
                }
            }
            "array" => {
                let n = self.size()?;
                self.st.push(arr(vec![V::Null; n], false));
            }
            "packedarray" => {
                let n = self.size()?;
                let i = self.st.len().checked_sub(n).ok_or(E::Stop)?;
                let v = self.st.split_off(i);
                self.st.push(arr(v, false));
            }
            "aload" => {
                let a = self.array()?;
                if self.st.len() + a.borrow().len() > STACK_MAX {
                    return self.limit();
                }
                self.st.extend(a.borrow().iter().cloned());
                self.st.push(V::Arr(a, false));
            }
            "astore" => {
                let a = self.array()?;
                let n = a.borrow().len();
                let i = self.st.len().checked_sub(n).ok_or(E::Stop)?;
                a.borrow_mut().0 = self.st.split_off(i);
                self.st.push(V::Arr(a, false));
            }
            "getinterval" => {
                let (n, i, c) = (self.int()?, self.int()?, self.pop()?);
                let r = usize::try_from(i).map_err(|_| E::Stop)?..usize::try_from(i.saturating_add(n)).map_err(|_| E::Stop)?;
                self.room(r.len())?;
                let v = match &c {
                    V::Arr(a, x) => arr(a.borrow().get(r).ok_or(E::Stop)?.to_vec(), *x),
                    V::Str(s, x) => V::Str(Rc::new(RefCell::new(s.borrow().get(r).ok_or(E::Stop)?.to_vec())), *x),
                    _ => return Err(E::Stop),
                };
                self.st.push(v);
            }
            "putinterval" => {
                let (v, i, c) = (self.pop()?, usize::try_from(self.int()?).map_err(|_| E::Stop)?, self.pop()?);
                match (&c, &v) {
                    (V::Arr(a, _), V::Arr(b, _)) => {
                        let b = b.borrow().clone();
                        a.borrow_mut().get_mut(i..i + b.len()).ok_or(E::Stop)?.clone_from_slice(&b);
                    }
                    (V::Str(a, _), V::Str(b, _)) => {
                        let b = b.borrow().clone();
                        a.borrow_mut().get_mut(i..i + b.len()).ok_or(E::Stop)?.copy_from_slice(&b);
                    }
                    _ => return Err(E::Stop),
                }
            }
            "string" => {
                let n = self.size()?;
                self.st.push(text(vec![0; n]));
            }
            "cvs" | "cvrs" => {
                self.pop()?;
                if o == "cvrs" {
                    self.pop()?;
                }
                let s = self.pop()?.shown();
                self.room(s.len())?;
                self.st.push(text(s.chars().map(|c| c as u8).collect()));
            }
            "cvn" => {
                let (x, s) = match self.pop()? {
                    V::Str(s, x) => (x, latin(&s.borrow())),
                    _ => return Err(E::Stop),
                };
                self.room(s.len() / 4)?;
                self.st.push(V::Name(s.into(), x));
            }
            "cvx" | "cvlit" => {
                let x = o == "cvx";
                let v = match self.pop()? {
                    V::Name(n, _) => V::Name(n, x),
                    V::Str(s, _) => V::Str(s, x),
                    V::Arr(a, _) => V::Arr(a, x),
                    v => v,
                };
                self.st.push(v);
            }
            "xcheck" => {
                let v = self.pop()?;
                self.st.push(V::Bool(matches!(v, V::Name(_, true) | V::Str(_, true) | V::Arr(_, true) | V::Op(_))));
            }
            "rcheck" | "wcheck" => {
                self.pop()?;
                self.st.push(V::Bool(true));
            }
            "readonly" | "executeonly" | "noaccess" | "bind" => {}
            "type" => {
                let k = self.pop()?.kind();
                self.st.push(V::Name(k.into(), true));
            }
            "search" | "anchorsearch" => {
                let (seek, s) = (self.bytes()?, self.bytes()?);
                self.room(s.len())?;
                // `find` braucht bei langen, fast gleichen Texten Länge × Länge; die Suche der Standard-Bibliothek nicht
                let i = if o == "search" {
                    let t = latin(&s);
                    t.find(&latin(&seek)).map(|i| t[..i].chars().count())
                } else {
                    s.starts_with(&seek).then_some(0)
                };
                match i {
                    Some(i) => {
                        self.st.extend([text(s[i + seek.len()..].to_vec()), text(seek)]);
                        if o == "search" {
                            self.st.push(text(s[..i].to_vec()));
                        }
                        self.st.push(V::Bool(true));
                    }
                    None => self.st.extend([text(s), V::Bool(false)]),
                }
            }
            "token" => {
                let c = self.pop()?;
                match c {
                    V::Str(s, _) => {
                        self.srcs.push(Src { b: Rc::new(s.borrow().clone()), pos: 0 });
                        let r = self.token(self.srcs.len() - 1, 0);
                        let rest = self.srcs.pop().map(|s| s.b[s.pos.min(s.b.len())..].to_vec()).unwrap_or_default();
                        self.room(rest.len() / 16)?;
                        match r? {
                            Some(Tok::Val(v)) => self.st.extend([text(rest), v, V::Bool(true)]),
                            _ => self.st.push(V::Bool(false)),
                        }
                    }
                    V::File(_) => match self.token(0, 0)? {
                        Some(Tok::Val(v)) => self.st.extend([v, V::Bool(true)]),
                        _ => self.st.push(V::Bool(false)),
                    },
                    _ => return Err(E::Stop),
                }
            }
            "matrix" => {
                self.room(SMALL)?;
                self.st.push(arr([1.0, 0.0, 0.0, 1.0, 0.0, 0.0].map(V::Real).to_vec(), false));
            }
            "currentmatrix" | "defaultmatrix" | "identmatrix" => {
                let a = self.array()?;
                let m = match o {
                    "currentmatrix" => self.g.ctm,
                    "defaultmatrix" => [DEV, 0.0, 0.0, DEV, 0.0, 0.0],
                    _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                };
                self.put_mat(a, m);
            }
            "setmatrix" => self.g.ctm = Self::mat_of(&self.array()?)?,
            "initmatrix" => self.g.ctm = [DEV, 0.0, 0.0, DEV, 0.0, 0.0],
            "concat" => {
                let m = Self::mat_of(&self.array()?)?;
                self.g.ctm = mul(&self.g.ctm, &m);
            }
            "concatmatrix" => {
                let (to, b, a) = (self.array()?, self.array()?, self.array()?);
                let m = mul(&Self::mat_of(&b)?, &Self::mat_of(&a)?);
                self.put_mat(to, m);
            }
            "invertmatrix" => {
                let (to, a) = (self.array()?, self.array()?);
                let m = inverse(&Self::mat_of(&a)?)?;
                self.put_mat(to, m);
            }
            "translate" => self.turn(|s| s.nums().map(|[x, y]| [1.0, 0.0, 0.0, 1.0, x, y]))?,
            "scale" => self.turn(|s| s.nums().map(|[x, y]| [x, 0.0, 0.0, y, 0.0, 0.0]))?,
            "rotate" => self.turn(|s| {
                let (sn, c) = s.n()?.to_radians().sin_cos();
                Ok([c, sn, -sn, c, 0.0, 0.0])
            })?,
            "transform" => self.convert(false, false)?,
            "itransform" => self.convert(true, false)?,
            "dtransform" => self.convert(false, true)?,
            "idtransform" => self.convert(true, true)?,
            "gsave" | "save" => {
                if self.gs.len() > 5000 {
                    return self.limit();
                }
                self.gs.push((self.g.clone(), o == "save"));
                if o == "save" {
                    self.st.push(V::Save);
                }
            }
            "grestore" => self.restore(false),
            "grestoreall" => self.restore(true),
            "restore" => {
                self.pop()?;
                self.restore(true);
                self.gs.pop();
            }
            "initgraphics" => {
                self.g.ctm = [DEV, 0.0, 0.0, DEV, 0.0, 0.0];
                self.g.path = Rc::default();
                self.g.clip = Clip::default();
                self.new_id();
            }
            "initclip" => self.g.clip = Clip::default(),
            // der Pfad selbst bleibt stehen
            "clip" | "eoclip" => self.mask(o == "eoclip"),
            "gstate" | "currentgstate" => {
                if o == "currentgstate" {
                    self.pop()?;
                }
                self.st.push(dict());
            }
            "setgstate" => drop(self.pop()?),
            "newpath" => {
                self.g.path = Rc::default();
                self.new_id();
            }
            "moveto" => {
                let [x, y] = self.nums()?;
                self.move_to(x, y)?;
            }
            "lineto" => {
                let [x, y] = self.nums()?;
                self.line(x, y)?;
            }
            "rmoveto" | "rlineto" => {
                let [x, y] = self.nums()?;
                let (a, b) = self.here()?;
                if o == "rmoveto" { self.move_to(a + x, b + y)? } else { self.line(a + x, b + y)? }
            }
            "curveto" => {
                let c = self.nums()?;
                self.curve(c)?;
            }
            "rcurveto" => {
                let c: [f64; 6] = self.nums()?;
                let (a, b) = self.here()?;
                self.curve([a + c[0], b + c[1], a + c[2], b + c[3], a + c[4], b + c[5]])?;
            }
            "arc" | "arcn" => {
                let [x, y, r, a, b] = self.nums()?;
                self.arc(x, y, r, a, b, o == "arc")?;
            }
            "arct" => {
                let v = self.nums()?;
                self.arc_tangent(v)?;
            }
            "arcto" => {
                let v = self.nums()?;
                let t = self.arc_tangent(v)?;
                self.st.extend(t.map(V::Real));
            }
            "closepath" => self.close()?,
            "currentpoint" => {
                let (x, y) = self.here()?;
                self.st.extend([V::Real(x), V::Real(y)]);
            }
            "pathbbox" => {
                let all: Vec<Pt> = self.g.path.iter().flat_map(|s| s.pts.iter()).map(|p| Pt { x: p.x, y: p.y }).collect();
                if all.is_empty() {
                    return Err(E::Stop);
                }
                let (b, m) = (bounds(&all), inverse(&self.g.ctm)?);
                let c: Vec<Pt> = [(0, 1), (2, 1), (2, 3), (0, 3)].map(|(i, j)| at(&m, b[i], b[j])).map(|(x, y)| Pt { x, y }).to_vec();
                self.st.extend(bounds(&c).map(V::Real));
            }
            "clippath" => {
                let p = self.page.unwrap_or([0.0, 0.0, 612.0 * DEV, 792.0 * DEV]);
                let pts = vec![Pt { x: p[0], y: p[1] }, Pt { x: p[2], y: p[1] }, Pt { x: p[2], y: p[3] }, Pt { x: p[0], y: p[3] }];
                self.new_id();
                self.g.path = Rc::new(vec![Sub { pts, closed: true }]);
                self.g.edge = true;
            }
            "pathforall" => {
                let (close, _curve, line, mv) = (self.pop()?, self.pop()?, self.pop()?, self.pop()?);
                let (path, m) = (self.g.path.clone(), inverse(&self.g.ctm)?);
                for s in path.iter() {
                    for (i, p) in s.pts.iter().enumerate() {
                        self.step()?;
                        let (x, y) = at(&m, p.x, p.y);
                        self.st.extend([V::Real(x), V::Real(y)]);
                        self.exec(if i == 0 { mv.clone() } else { line.clone() })?;
                    }
                    if s.closed {
                        self.exec(close.clone())?;
                    }
                }
            }
            "fill" | "eofill" => self.paint(true),
            "stroke" => self.paint(false),
            "ufill" | "ueofill" | "ustroke" => drop(self.pop()?),
            "rectfill" | "rectstroke" | "rectclip" => {
                // vor den vier Zahlen kann eine Matrix für den Stift stehen, oder alles steckt in einer Liste
                let mut list = vec![];
                if self.top_is_array() {
                    let a = self.array()?.borrow().clone();
                    if a.len() == 6 && matches!(self.st.last(), Some(V::Int(_) | V::Real(_))) {
                        list.push(self.nums::<4>()?);
                    } else {
                        for c in a.chunks_exact(4) {
                            list.push([c[0].num()?, c[1].num()?, c[2].num()?, c[3].num()?]);
                        }
                    }
                } else {
                    list.push(self.nums::<4>()?);
                }
                if o == "rectclip" {
                    self.g.path = Rc::default();
                    for r in list {
                        self.rect(r)?;
                    }
                    self.mask(false);
                    self.g.path = Rc::default();
                    self.new_id();
                    return Ok(());
                }
                let old = (self.g.path.clone(), self.g.id, self.g.edge);
                for r in list {
                    self.g.path = Rc::default();
                    self.rect(r)?;
                    self.paint(o == "rectfill");
                }
                (self.g.path, self.g.id, self.g.edge) = old;
            }
            "setgray" => {
                let v = self.n()?;
                (self.g.white, self.g.comps) = (v > 0.999, 1);
            }
            "setrgbcolor" => {
                let v: [f64; 3] = self.nums()?;
                (self.g.white, self.g.comps) = (v.iter().all(|c| *c > 0.999), 3);
            }
            "setcmykcolor" => {
                let v: [f64; 4] = self.nums()?;
                (self.g.white, self.g.comps) = (v.iter().all(|c| *c < 0.001), 4);
            }
            "sethsbcolor" => {
                let v: [f64; 3] = self.nums()?;
                (self.g.white, self.g.comps) = (v[1] < 0.001 && v[2] > 0.999, 3);
            }
            "setcolorspace" => {
                let v = self.pop()?;
                (self.g.comps, self.g.white) = (comps(&v, 0), false);
            }
            "setcolor" => {
                if matches!(self.st.last(), Some(V::Dict(_) | V::Null)) {
                    self.pop()?;
                    return Ok(());
                }
                let mut v = vec![];
                for _ in 0..self.g.comps {
                    v.push(self.n()?);
                }
                self.g.white = match v.len() {
                    1 | 3 => v.iter().all(|c| *c > 0.999),
                    _ => v.iter().all(|c| *c < 0.001),
                };
            }
            "setpattern" => {
                self.pop()?;
                self.g.white = false;
            }
            "makepattern" => drop(self.pop()?),
            "showpage" => {
                if !self.out.is_empty() {
                    self.res.pages = find(&self.srcs[0].b, b"%%Page:", self.srcs[0].pos).is_some();
                    return Err(E::Quit);
                }
                self.g.path = Rc::default();
                self.new_id();
            }
            "findfont" => {
                let k = self.pop()?;
                self.room(256)?;
                self.font(k);
            }
            "scalefont" | "makefont" => drop(self.pop()?),
            "definefont" => {
                let (f, _) = (self.pop()?, self.pop()?);
                self.st.push(f);
            }
            "stringwidth" => {
                self.pop()?;
                self.st.extend([V::Real(0.0), V::Real(0.0)]);
            }
            "image" | "imagemask" | "colorimage" => self.image(o)?,
            "currentfile" => self.st.push(V::File(None)),
            "filter" => {
                let V::Name(n, _) = self.pop()? else { return Err(E::Stop) };
                // davor stehen je nach Filter noch Angaben, dann die Quelle
                for _ in 0..5 {
                    if let V::File(f) = self.pop()? {
                        self.st.push(V::File(f.or(if &*n == "SubFileDecode" { None } else { Some(n) })));
                        return Ok(());
                    }
                }
                return Err(E::Stop);
            }
            "readhexstring" | "readstring" | "readline" => {
                let (V::Str(s, _), V::File(f)) = (self.pop()?, self.pop()?) else { return Err(E::Stop) };
                let want = s.borrow().len();
                let mut v: Vec<u8> = vec![];
                let mut full = true;
                if f.is_some() {
                    // gefilterte Daten braucht hier niemand
                    full = false;
                } else if o == "readhexstring" {
                    let mut half = None;
                    while v.len() < want {
                        let Some(c) = self.byte(0) else {
                            full = false;
                            break;
                        };
                        self.srcs[0].pos += 1;
                        if let Some(d) = (c as char).to_digit(16) {
                            match half.take() {
                                None => half = Some(d as u8),
                                Some(h) => v.push(h * 16 + d as u8),
                            }
                        }
                    }
                } else if o == "readstring" {
                    let src = &mut self.srcs[0];
                    let e = (src.pos + want).min(src.b.len());
                    v = src.b[src.pos.min(e)..e].to_vec();
                    full = v.len() == want;
                    src.pos = e;
                } else {
                    loop {
                        let Some(c) = self.byte(0) else {
                            full = false;
                            break;
                        };
                        self.srcs[0].pos += 1;
                        if c == b'\n' || c == b'\r' {
                            if c == b'\r' && self.byte(0) == Some(b'\n') {
                                self.srcs[0].pos += 1;
                            }
                            break;
                        }
                        v.push(c);
                    }
                    v.truncate(want);
                }
                self.steps += v.len() as u64 / 16;
                self.room(v.len() / 8)?;
                self.st.extend([text(v), V::Bool(full)]);
            }
            "read" => {
                self.pop()?;
                match self.byte(0) {
                    Some(c) => {
                        self.srcs[0].pos += 1;
                        self.st.extend([V::Int(c as i64), V::Bool(true)]);
                    }
                    None => self.st.push(V::Bool(false)),
                }
            }
            "flushfile" => {
                if let V::File(Some(f)) = self.pop()? {
                    self.skip_filter(&f)?;
                }
            }
            "bytesavailable" => {
                self.pop()?;
                self.st.push(V::Int((self.srcs[0].b.len() - self.srcs[0].pos.min(self.srcs[0].b.len())) as i64));
            }
            "status" => {
                let v = self.pop()?;
                self.st.push(V::Bool(matches!(v, V::File(_))));
            }
            // eingebettete Schrift: verschlüsselte Daten bis zu diesem Wort
            "eexec" => {
                self.pop()?;
                self.skip_to(b"cleartomark", true)?;
            }
            "findresource" => {
                let (_, k) = (self.pop()?, self.pop()?);
                self.room(256)?;
                self.font(k);
            }
            "resourcestatus" => {
                self.pop()?;
                self.pop()?;
                self.st.push(V::Bool(false));
            }
            "defineresource" => {
                let (_, v, _) = (self.pop()?, self.pop()?, self.pop()?);
                self.st.push(v);
            }
            "resourceforall" => {
                for _ in 0..4 {
                    self.pop()?;
                }
            }
            "findencoding" => {
                self.pop()?;
                self.room(256)?;
                self.st.push(arr(vec![name(".notdef"); 256], false));
            }
            "findcolorrendering" => {
                self.pop()?;
                self.st.extend([name("Default"), V::Bool(false)]);
            }
            "internaldict" => {
                self.pop()?;
                self.st.push(dict());
            }
            _ => self.missing = true,
        }
        Ok(())
    }

    /// Schrift: ein Wörterbuch mit dem, was Vorspänne darin suchen
    fn font(&mut self, k: V) {
        let mut d: HashMap<Key, V> = HashMap::new();
        let unit = [0.001, 0.0, 0.0, 0.001, 0.0, 0.0].map(V::Real).to_vec();
        d.insert(Key::Name("FontName".into()), k);
        d.insert(Key::Name("FontType".into()), V::Int(1));
        d.insert(Key::Name("FontMatrix".into()), arr(unit, false));
        d.insert(Key::Name("FontBBox".into()), arr(vec![V::Int(0); 4], false));
        d.insert(Key::Name("Encoding".into()), arr(vec![name(".notdef"); 256], false));
        d.insert(Key::Name("CharStrings".into()), dict());
        d.insert(Key::Name("FontInfo".into()), dict());
        self.st.push(V::Dict(Rc::new(RefCell::new(Table(d)))));
    }

    fn ask(&mut self, o: &str) {
        let none = || arr(vec![], true);
        let v = match o {
            "currentmiterlimit" => vec![V::Int(10)],
            "currentlinewidth" | "currentflat" => vec![V::Int(1)],
            "currentdash" => vec![arr(vec![], false), V::Int(0)],
            "currentscreen" => vec![V::Int(60), V::Int(45), none()],
            "currentcolorscreen" => (0..4).flat_map(|_| [V::Int(60), V::Int(45), none()]).collect(),
            "currenttransfer" | "currentblackgeneration" | "currentundercolorremoval" => vec![none()],
            "currentcolortransfer" => vec![none(), none(), none(), none()],
            "currentoverprint" | "currentstrokeadjust" | "currentglobal" | "currentpacking" => vec![V::Bool(false)],
            "currenthalftone" | "currentpagedevice" | "currentsystemparams" | "currentuserparams" | "currentcolorrendering" | "currentdistillerparams" => vec![dict()],
            "currentcolorspace" => vec![arr(vec![name("DeviceGray")], false)],
            "currentrgbcolor" | "currenthsbcolor" => vec![V::Int(0); 3],
            "currentcmykcolor" => vec![V::Int(0), V::Int(0), V::Int(0), V::Int(1)],
            "languagelevel" => vec![V::Int(2)],
            "version" => vec![text(b"2017".to_vec())],
            "product" => vec![text(b"CNC Craft".to_vec())],
            "vmstatus" => vec![V::Int(1), V::Int(100_000), V::Int(10_000_000)],
            "currentcachedparams" => vec![V::Mark],
            "currentfont" => {
                self.font(name("Courier"));
                return;
            }
            _ => vec![V::Int(0)],
        };
        self.st.extend(v);
    }
}

/// Anzahl Farbwerte eines Farbraums
fn comps(v: &V, deep: usize) -> usize {
    let one = |n: &str| match n {
        "DeviceRGB" | "CIEBasedABC" => 3,
        "DeviceCMYK" => 4,
        _ => 1,
    };
    match v {
        V::Name(n, _) => one(n),
        V::Arr(a, _) if deep < 4 => {
            let a = a.borrow();
            match (a.first(), a.get(1)) {
                (Some(V::Name(n, _)), Some(V::Arr(l, _))) if &**n == "DeviceN" => l.borrow().len().clamp(1, 32),
                (Some(V::Name(n, _)), Some(V::Dict(d))) if &**n == "ICCBased" => d.borrow().get(&Key::Name("N".into())).and_then(|v| v.num().ok()).unwrap_or(3.0).clamp(1.0, 32.0) as usize,
                (Some(V::Name(n, _)), _) => one(n),
                _ => 1,
            }
        }
        _ => 1,
    }
}

fn bounds(p: &[Pt]) -> [f64; 4] {
    p.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)])
}

/// Text in runden Klammern ab `i`; gibt ihn und die Stelle dahinter
fn string(b: &[u8], mut i: usize) -> (Vec<u8>, usize) {
    let (mut out, mut depth) = (vec![], 1);
    while i < b.len() {
        let c = b[i];
        i += 1;
        match c {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            b'\\' => {
                let Some(e) = b.get(i).copied() else { break };
                i += 1;
                match e {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'0'..=b'7' => {
                        let mut v = (e - b'0') as u32;
                        for _ in 0..2 {
                            match b.get(i) {
                                Some(d @ b'0'..=b'7') => {
                                    v = v * 8 + (d - b'0') as u32;
                                    i += 1;
                                }
                                _ => break,
                            }
                        }
                        out.push(v as u8);
                    }
                    b'\r' => i += usize::from(b.get(i) == Some(&b'\n')),
                    b'\n' => {}
                    e => out.push(e),
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    (out, i)
}

/// Blatt laut Kopf: %%HiResBoundingBox oder %%BoundingBox (auch „(atend)“ am Schluss), in Punkten
fn page_of(b: &[u8]) -> Option<[f64; 4]> {
    for k in [&b"%%HiResBoundingBox:"[..], b"%%BoundingBox:"] {
        let mut from = 0;
        while let Some(i) = find(b, k, from) {
            from = i + k.len();
            let line: Vec<u8> = b[from..].iter().copied().take(200).take_while(|c| *c != b'\n' && *c != b'\r').collect();
            let v: Vec<f64> = latin(&line).split_whitespace().filter_map(|t| t.parse().ok()).collect();
            if v.len() == 4 && v.iter().all(|x| x.is_finite()) && v[2] > v[0] && v[3] > v[1] {
                return Some([v[0], v[1], v[2], v[3]]);
            }
        }
    }
    None
}

/// EPS mit Vorschaubild (DOS): Kopf aus 30 Bytes, darin steht, wo der PostScript-Teil liegt
fn body(b: &[u8]) -> &[u8] {
    if b.starts_with(&[0xC5, 0xD0, 0xD3, 0xC6]) && b.len() > 12 {
        let n = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let a = n(4).min(b.len());
        return &b[a..a.saturating_add(n(8)).min(b.len())];
    }
    b
}

pub fn is_ps(b: &[u8]) -> bool {
    let b = body(b);
    let i = b.iter().take(64).position(|c| !ws(*c) && *c != 4).unwrap_or(0);
    b[i.min(b.len())..].starts_with(b"%!")
}

fn run(src: Vec<u8>) -> Parsed {
    let page = page_of(&src);
    let mut p = Ps::new(src);
    p.page = page.map(|b| b.map(|v| v * DEV));
    let _ = p.run_src(0);
    let mut paths = std::mem::take(&mut p.out);
    // Stücke ganz außerhalb des Blatts zeigt kein Programm (Hilfslinien, Druckmarken); passt das Blatt nicht, bleibt alles
    if let Some(b) = p.page {
        let tol = DEV;
        let inside = |q: &Path| {
            let c = bounds(&q.pts);
            c[0] <= b[2] + tol && c[2] >= b[0] - tol && c[1] <= b[3] + tol && c[3] >= b[1] - tol
        };
        if paths.iter().any(inside) {
            paths.retain(inside);
        }
    }
    for q in paths.iter_mut().flat_map(|q| q.pts.iter_mut()) {
        (q.x, q.y) = (q.x / DEV * PT_TO_MM, q.y / DEV * PT_TO_MM);
    }
    let mut res = std::mem::take(&mut p.res);
    // Wörterbücher zeigen aufeinander: leeren, sonst bliebe der Speicher belegt
    for d in p.dicts.iter().chain([&p.sys, &p.user]) {
        d.borrow_mut().clear();
    }
    (res.ps, res.paths) = (true, paths);
    res
}

pub fn parse_eps(bytes: &[u8]) -> Parsed {
    if !is_ps(bytes) {
        return Parsed::default();
    }
    let src = body(bytes).to_vec();
    // eigener Faden mit großem Stapel: verschachtelte Abläufe rufen sich selbst auf
    let h = std::thread::Builder::new().stack_size(128 << 20).spawn(move || run(src));
    h.ok().and_then(|h| h.join().ok()).unwrap_or(Parsed { ps: true, cut: true, ..Parsed::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eps(body: &str) -> Parsed {
        parse_eps(format!("%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 720 720\n{body}").as_bytes())
    }
    /// Punkte in Punkten (1/72 Zoll) auf zwei Stellen
    fn pts(p: &Path) -> Vec<(f64, f64)> {
        p.pts.iter().map(|q| ((q.x / PT_TO_MM * 100.0).round() / 100.0, (q.y / PT_TO_MM * 100.0).round() / 100.0)).collect()
    }

    #[test]
    fn lines_rectangles_and_units() {
        // 72 Punkte = 1 Zoll = 25,4 mm
        let p = eps("newpath 0 0 moveto 72 0 lineto 72 144 lineto closepath stroke 10 20 moveto 5 0 rlineto stroke");
        assert_eq!(p.paths.len(), 2);
        assert!(p.ps && p.paths[0].closed && !p.paths[1].closed && !p.cut);
        assert!((p.paths[0].pts[2].x - 25.4).abs() < 1e-9 && (p.paths[0].pts[2].y - 50.8).abs() < 1e-9);
        assert_eq!(pts(&p.paths[1]), [(10.0, 20.0), (15.0, 20.0)]);
        // gefüllt und gestrichen ist derselbe Umriss, nicht zwei; ein offener wird beim Füllen geschlossen
        let p = eps("0 0 moveto 10 0 lineto 10 10 lineto gsave 1 0 0 setrgbcolor fill grestore 0 setgray stroke");
        assert_eq!((p.paths.len(), p.paths[0].closed), (1, true));
        assert_eq!(eps("5 5 20 30 rectfill [0 0 1 1 50 50 2 2] rectstroke").paths.len(), 3);
        // Schnittmaske ist keine Zeichnung, `moveto` allein auch nicht
        assert!(eps("0 0 moveto 9 0 lineto 9 9 lineto clip newpath 3 3 moveto stroke clippath fill").paths.is_empty());
    }

    #[test]
    fn own_shortcuts_loops_and_matrices() {
        // so sehen echte Dateien aus: eigene Kurzbefehle mit bind def
        let p = eps("/m {moveto} bind def /l /lineto load def /cp {closepath} bind def /s {stroke} def\n0 0 m 30 0 l 30 30 l cp s");
        assert_eq!(pts(&p.paths[0]), [(0.0, 0.0), (30.0, 0.0), (30.0, 30.0)]);
        // drei Quadrate in einer Schleife, jedes 20 weiter
        let p = eps("/sq { gsave 0 translate 0 0 moveto 10 0 lineto 10 10 lineto 0 10 lineto closepath stroke grestore } def 100 20 140 { sq } for");
        assert_eq!(p.paths.iter().map(|q| pts(q)[0].0).collect::<Vec<_>>(), [100.0, 120.0, 140.0]);
        // drehen um 90°, dann doppelt so groß: (10, 0) → (0, 20)
        let p = eps("2 dup scale 90 rotate 0 0 moveto 10 0 lineto stroke");
        assert_eq!(pts(&p.paths[0])[1], (0.0, 20.0));
        // 6 array astore concat wie bei Cairo, und Runden auf Gerätepunkte wie in alten Vorspännen verzerrt nichts
        let p = eps("/cm {6 array astore concat} bind def 1 0 0 -1 0 100 cm /r {transform round exch round exch itransform} def 1.234 5.678 r moveto 50 5.678 r lineto stroke");
        assert_eq!(pts(&p.paths[0]), [(1.23, 94.32), (50.0, 94.32)]);
        // Wörterbücher, ifelse, stopped, Zeichenketten als Programm
        let p = eps("/d 5 dict def d begin /x 7 def end d /x get 7 eq { (3 4 moveto 8 9 lineto) cvx exec } { 0 0 moveto } ifelse { nosuch } stopped { stroke } if");
        assert_eq!(pts(&p.paths[0]), [(3.0, 4.0), (8.0, 9.0)]);
    }

    /// So schreiben Inkscape und andere Programme mit Cairo: Blatt auf dem Kopf, eigener Befehl für Rechtecke, weißer Grund
    #[test]
    fn cairo_files() {
        let p = parse_eps(
            br"%!PS-Adobe-3.0 EPSF-3.0
%%Creator: cairo 1.16.0
%%BoundingBox: 0 0 200 100
%%BeginProlog
50 dict begin
/q { gsave } bind def
/Q { grestore } bind def
/cm { 6 array astore concat } bind def
/m { moveto } bind def
/l { lineto } bind def
/c { curveto } bind def
/h { closepath } bind def
/re { exch dup neg 3 1 roll 5 3 roll moveto 0 rlineto
      0 exch rlineto 0 rlineto closepath } bind def
/S { stroke } bind def
/f { fill } bind def
/f* { eofill } bind def
/pdfmark where { pop globaldict /?pdfmark /exec load put }
    { globaldict begin /?pdfmark /pop load def /pdfmark /cleartomark load def end } ifelse
/g { setgray } bind def
%%EndProlog
%%Page: 1 1
q 0 0 200 100 rectclip
1 0 0 -1 0 100 cm q
1 g
0 0 200 100 re f
0 g
10 20 80 60 re S
150 50 m 150 61.05 141.05 70 130 70 c 118.95 70 110 61.05 110 50 c 110 38.95 118.95 30 130 30 c 141.05 30 150 38.95 150 50 c h
f*
Q Q
showpage
end
%%EOF",
        );
        assert_eq!((p.paths.len(), p.pages, p.cut), (2, false, false));
        assert_eq!(pts(&p.paths[0]), [(10.0, 80.0), (90.0, 80.0), (90.0, 20.0), (10.0, 20.0)]);
        let b = bounds(&p.paths[1].pts).map(|v| (v / PT_TO_MM).round());
        assert_eq!(b, [110.0, 30.0, 150.0, 70.0]);
    }

    #[test]
    fn curves_and_arcs() {
        // voller Kreis: alle Punkte auf dem Radius, geschlossen, Fläche π r²
        let p = eps("100 100 50 0 360 arc closepath stroke");
        let q = &p.paths[0];
        assert!(q.closed && q.pts.len() > 30);
        let c = 100.0 * PT_TO_MM;
        for a in &q.pts {
            assert!(((a.x - c).hypot(a.y - c) - 50.0 * PT_TO_MM).abs() < 0.02, "{a:?}");
        }
        // Viertel im Uhrzeigersinn von 90° nach 0°: endet rechts
        let p = eps("0 0 moveto 0 0 10 90 0 arcn stroke");
        let l = pts(&p.paths[0]);
        assert_eq!((l[0], l[1], *l.last().unwrap()), ((0.0, 0.0), (0.0, 10.0), (10.0, 0.0)));
        // Ecke mit Radius 5: Berührpunkte (5, 10) … (10, 5) an der Ecke (10, 10)
        let p = eps("0 10 moveto 10 10 10 0 5 arcto 4 { pop } repeat 10 0 lineto stroke");
        let l = pts(&p.paths[0]);
        assert_eq!((l[1], l[l.len() - 2], l[l.len() - 1]), ((5.0, 10.0), (10.0, 5.0), (10.0, 0.0)));
        assert!(l[2..l.len() - 2].iter().all(|q| ((q.0 - 5.0).hypot(q.1 - 5.0) - 5.0).abs() < 0.03), "{l:?}");
        let p = eps("0 0 moveto 0 10 20 10 20 0 curveto stroke");
        let top = p.paths[0].pts.iter().map(|q| q.y / PT_TO_MM).fold(0.0, f64::max);
        assert!((top - 7.5).abs() < 0.05, "{top}");
    }

    #[test]
    fn masks() {
        let count = |s: &str| {
            let p = eps(s);
            (p.paths.iter().map(|p| pts(p).iter().fold([f64::MAX, f64::MIN], |b, q| [b[0].min(q.0.round()), b[1].max(q.0.round())])).collect::<Vec<_>>(), p.clipped)
        };
        let sq = "/sq { newpath 0 moveto dup 0 rlineto 0 72 rlineto neg 0 rlineto closepath } def ";
        assert_eq!(count(&format!("{sq} 144 0 sq clip 72 72 sq fill")), (vec![[72.0, 144.0]], 0));
        assert_eq!(count(&format!("{sq} gsave 144 0 sq clip 288 72 sq fill grestore 288 72 sq fill")), (vec![[72.0, 144.0], [72.0, 360.0]], 1));
        assert_eq!(count(&format!("{sq} 0 0 144 720 rectclip 288 72 sq stroke 144 300 sq fill initclip 144 300 sq fill")), (vec![[72.0, 144.0], [300.0, 444.0]], 2));
        // Blattrand und Buchstaben als Maske: nichts verschwindet
        assert_eq!(count(&format!("{sq} clippath clip newpath 72 700 sq fill")).0, [[700.0, 772.0]]);
        assert_eq!(count(&format!("{sq} /Helvetica findfont 9 scalefont setfont newpath 0 0 moveto (A) false charpath clip newpath 72 0 sq fill")).0, [[0.0, 72.0]]);
    }

    #[test]
    fn text_pictures_and_fonts_are_skipped() {
        let p = eps("/Helvetica findfont 12 scalefont setfont 10 10 moveto (Hi) show ( ) show\n/s 2 string def 2 2 8 [2 0 0 2 0 0] { currentfile s readhexstring pop } image\n00ff ff00\n0 0 moveto 9 9 lineto stroke");
        assert_eq!((p.texts, p.images, p.paths.len()), (1, 1, 1));
        // Bild mit Wörterbuch und gepackten Daten: es geht hinter den Daten weiter
        let p = eps("/DeviceRGB setcolorspace << /ImageType 1 /Width 4 /Height 4 /BitsPerComponent 8 /Decode [0 1 0 1 0 1] /ImageMatrix [4 0 0 4 0 0] /DataSource currentfile /ASCII85Decode filter /FlateDecode filter >> image\nGb\"0F_%\"1&#(m) moveto lineto~>\n1 1 moveto 5 5 lineto stroke");
        assert_eq!((p.images, p.paths.len(), p.cut), (1, 1, false));
        // binäre Daten fangen genau hinter dem Befehl an
        let mut b = b"%!PS\n/s 4 string def 4 1 8 [1 0 0 1 0 0] { currentfile s readstring pop } image\n".to_vec();
        b.extend([b'}', b'(', 0, b'{']);
        b.extend(b"\n2 2 moveto 4 4 lineto stroke");
        assert_eq!(parse_eps(&b).paths.len(), 1);
        // verschlüsselte Schrift
        assert_eq!(eps("mark currentfile eexec\n8a7f}{((\ncleartomark 0 0 moveto 1 5 lineto stroke").paths.len(), 1);
    }

    #[test]
    fn page_background_guides_and_second_page() {
        // weiße Fläche über das ganze Blatt: weg; dieselbe in Rot oder mit Rand: bleibt
        assert_eq!(eps("1 setgray 0 0 720 720 rectfill 0 setgray 0 0 moveto 9 9 lineto stroke").paths.len(), 1);
        assert_eq!(eps("1 0 0 setrgbcolor 0 0 720 720 rectfill").paths.len(), 1);
        assert_eq!(eps("0 0 moveto 720 0 lineto 720 720 lineto 0 720 lineto closepath gsave 1 setgray fill grestore 0 setgray stroke").paths.len(), 1);
        // Hilfslinie weit außerhalb
        assert_eq!(eps("5000 0 moveto 5000 100 lineto stroke 0 0 moveto 9 9 lineto stroke").paths.len(), 1);
        let p = eps("%%Page: 1 1\n0 0 moveto 9 9 lineto stroke showpage\n%%Page: 2 2\n0 0 moveto 9 8 lineto stroke showpage");
        assert_eq!((p.paths.len(), p.pages), (1, true));
    }

    /// Alte Illustrator-Datei ohne ihren Vorspann: die bekannten Kurzbefehle gelten trotzdem
    #[test]
    fn illustrator_without_its_prolog() {
        let p = eps("0 A 0 R 0 0 0 1 k 0 0 0 1 K 1 i 0 J 0 j 1 w 4 M []0 d\n10 10 m 20 10 l 20 20 L 10 20 10 15 10 10 c f\n30 30 m 40 30 L S");
        assert_eq!((p.paths.len(), p.paths[0].closed, p.paths[1].closed), (2, true, false));
    }

    #[test]
    fn dos_header_and_other_files() {
        let ps = b"%!PS-Adobe-3.0 EPSF-3.0\n0 0 moveto 9 9 lineto stroke";
        let mut b = vec![0xC5, 0xD0, 0xD3, 0xC6, 30, 0, 0, 0, ps.len() as u8, 0, 0, 0];
        b.resize(30, 0);
        b.extend(ps);
        b.extend([1, 2, 3, 4]);
        assert_eq!((is_ps(&b), parse_eps(&b).paths.len()), (true, 1));
        for x in [&b"%PDF-1.4"[..], b"", b"hello", &[0xC5, 0xD0, 0xD3, 0xC6, 255, 255, 255, 255, 0, 0, 0, 0, 0]] {
            assert!(!is_ps(x) && !parse_eps(x).ps);
        }
    }

    /// Endlosschleifen, Speicherfresser und tiefe Verschachtelung enden schnell
    #[test]
    fn hostile_files_end() {
        let t0 = Instant::now();
        for s in [
            "/f { f } def f", "{ 0 } loop", "/a { b } def /b { a } def a", "1000000000 array", "{ 9999999 string } loop", "0 { dup dup } loop", "/d 1 dict def d /d d put d { } forall",
            "0 0 moveto { 9 9 lineto } loop", "{ gsave } loop", "/x /x cvx def x", "{ {stop} stopped } loop", "[ { 1 } loop", "1 0 div 0 0 moveto", "( ) ( ) search", "-5 array -1 string", "3 -1 roll 5 copy 9 index",
            "/s { (s) cvx exec } def s", "0 0 1e300 0 360 arc 1e308 dup scale 1e10 1e10 moveto 0 0 lineto stroke", "0 0 5 0 1e9 arc stroke", "9 0 2147483647 { } for", "-1e9 -1 -1e10 { pop } for",
        ] {
            let _ = eps(s);
        }
        let _ = eps(&"{".repeat(100_000));
        let _ = eps(&">".repeat(100_000));
        let _ = eps(&"[".repeat(400_000));
        assert!(t0.elapsed() < Duration::from_secs(60), "{:?}", t0.elapsed());
    }

    /// Schleifen, in denen schon ein einzelner Befehl lange dauert: Früher wurde nur alle 4096 Schritte auf die Uhr geschaut,
    /// so eine Datei hing minutenlang
    #[test]
    fn expensive_steps_end_quickly() {
        let path = "0 0 moveto 1 1 200000 { dup 7 mod lineto } for ";
        for s in [
            "/a 9000000 array def /b 9000000 array def 4294967296 { a b copy pop } repeat".to_string(),
            "/a 9000000 string def 0 1 4294967296 { pop a a eq pop } for".into(),
            "/a 9000000 string def { currentdict a known pop } loop".into(),
            "/a 9000000 array def { a { exit } forall } loop".into(),
            "/a 4000000 string def /b 2000000 string def b 1999999 1 put 4294967296 { a b search pop pop } repeat".into(),
            format!("{path} 4294967296 {{ gsave 1 1 lineto stroke grestore }} repeat"),
            format!("{path} {{ pathbbox clear }} loop"),
        ] {
            let t = Instant::now();
            assert!(eps(&s).cut, "{s}");
            assert!(t.elapsed() < Duration::from_secs(15), "{:?} {s}", t.elapsed());
        }
        // leere und billige Schleifen enden an der Zahl der Schritte
        for s in ["4294967296 { } repeat", "{ } loop", "0 0 1 { pop } for", "0 1 4294967296 { pop } for", "{ { } loop } loop", "{ (abc) { pop } forall } loop"] {
            assert!(eps(s).cut, "{s}");
        }
    }

    /// Eine lange Kette ineinander steckender Listen oder Wörterbücher: Beim Freigeben lief der Stapel über, das ganze Programm war weg
    #[test]
    fn long_chains_do_not_overflow_the_stack() {
        for new in ["1 array", "1 dict"] {
            let p = eps(&format!("0 0 moveto 9 9 lineto stroke {new} 3000000 {{ {new} dup 3 -1 roll 0 exch put }} repeat pop 5 5 moveto 9 5 lineto stroke"));
            assert!(!p.paths.is_empty(), "{new}");
        }
        assert!(eps("1 array { 1 array dup 3 -1 roll 0 exch put } loop").cut);
    }

    /// `forall` und `search` geben genau das heraus, was das Handbuch sagt
    #[test]
    fn forall_and_search() {
        let p = eps("[3 4 7 9] { } forall 4 2 roll moveto lineto stroke (\\001\\002) { } forall moveto 0 0 lineto stroke << /b 5 /a 2 >> { exch pop } forall moveto 0 0 lineto stroke");
        assert_eq!(p.paths.iter().map(|q| pts(q)[0]).collect::<Vec<_>>(), [(3.0, 4.0), (1.0, 2.0), (2.0, 5.0)]);
        // Umlaute sind ein Zeichen: davor 3, danach 2
        let p = eps("(\\344\\366\\374--xy) (--) search pop length exch pop exch length moveto 0 0 lineto stroke (abc) (x) search { } { pop 7 7 moveto 0 0 lineto stroke } ifelse (abc) (ab) anchorsearch { pop length 1 moveto 0 0 lineto stroke } if");
        assert_eq!(p.paths.iter().map(|q| pts(q)[0]).collect::<Vec<_>>(), [(3.0, 2.0), (7.0, 7.0), (1.0, 1.0)]);
    }

    /// jeder Befehl der Liste wird ausgeführt, und keiner stürzt mit leerem oder falschem Stapel ab
    #[test]
    fn every_operator_is_there() {
        let all: Vec<&'static str> = REST.split_whitespace().chain(DROP.iter().map(|d| d.0)).chain(TEXT.iter().map(|d| d.0)).chain(ASK.iter().copied()).collect();
        assert!(all.len() > 250, "{}", all.len());
        for o in all {
            for fill in [vec![], vec![V::Int(1); 14], vec![arr(vec![V::Int(1); 6], false); 8], vec![text(b"ab".to_vec()); 8], vec![dict(); 8], vec![V::File(None); 8], vec![V::Mark, V::Int(-3), V::Real(0.5)]] {
                let mut p = Ps::new(b"%! 1 2 3".to_vec());
                p.st = fill;
                let _ = p.op(o);
                assert!(!p.missing, "{o}");
            }
        }
    }

    /// CNC_EPS=Datei:Datei … zeigt, was der Leser darin findet (von Hand, mit echten Dateien)
    #[test]
    #[ignore]
    fn look_at_real_files() {
        for f in std::env::var("CNC_EPS").unwrap_or_default().split(':').filter(|f| !f.is_empty()) {
            let t = Instant::now();
            let p = parse_eps(&std::fs::read(f).unwrap());
            let all: Vec<Pt> = p.paths.iter().flat_map(|q| q.pts.iter()).map(|q| Pt { x: q.x, y: q.y }).collect();
            println!("{f}: {} paths, {} closed, {} points, box {:.1?} mm, texts {}, pictures {}, cut {}, {:?}", p.paths.len(), p.paths.iter().filter(|q| q.closed).count(), all.len(), bounds(&all), p.texts, p.images, p.cut, t.elapsed());
            if let Ok(o) = std::env::var("CNC_EPS_SVG") {
                let b = bounds(&all);
                let d: String = p.paths.iter().map(|q| {
                    let l: Vec<String> = q.pts.iter().map(|a| format!("{:.3} {:.3}", a.x - b[0], b[3] - a.y)).collect();
                    format!("M{}{}", l.join("L"), if q.closed { "z" } else { "" })
                }).collect();
                std::fs::write(&o, format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-2 -2 {:.2} {:.2}\" width=\"700\" height=\"900\"><path d=\"{d}\" fill=\"none\" stroke=\"black\" stroke-width=\"0.2\"/></svg>", b[2] - b[0] + 4.0, b[3] - b[1] + 4.0)).unwrap();
            }
        }
    }
}
