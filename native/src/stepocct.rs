//! STEP-DATEIEN IN DREIECKE UMRECHNEN – ohne Web-Ansicht
//!
//! Die App rechnet STEP mit OpenCascade (occt-import-js, LGPL-2.1) als WebAssembly in einem Web-Worker. Hier läuft
//! dieselbe Datei `public/occt/occt-import-js.wasm` in wasmtime; sie bleibt eine eigene, austauschbare Datei neben dem
//! Programm (gesucht wie die Schriften, fontlib.rs `root()`). Was sonst `occt-import-js.js` macht, steht hier: die 52
//! Einsprünge `a.a` … `a.Z` der Bibliothek (emscripten-Grundlagen, embind-Typen, `_emval_*`-Griffe) – nur so viel, wie
//! `ReadStepFile(Inhalt, Einstellungen)` braucht. Welcher Buchstabe was ist, steht am Ende von occt-import-js.js
//! (`wasmImports`); eine andere Version der Bibliothek muss dieselben Buchstaben haben.
//!
//! Sicherheit: eine fremde Datei kann nur den Wasm-Speicher durcheinander bringen. Es gibt keinen Zugriff auf Dateien
//! oder Netz, der Speicher ist begrenzt (`MAX_MEMORY`, `MAX_NUMBERS`), die Zeit auch (`MAX_TIME`), und jederzeit kann
//! abgebrochen werden. Gerechnet wird in einem eigenen Thread mit eigenem Stapel (`read`).
//!
//! Zwillings-Test: `tests/fixtures/step-twins.json` (native/tests/step-fixtures.ts) – dieselben Dateien mit der
//! Original-JavaScript-Seite in node gerechnet.
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wasmtime::{bail, Caller, Collector, Config, Engine, Extern, Instance, Linker, Memory, Module, Result, Store, Table, TypedFunc, UpdateDeadline, Val};

/// Speicher der Bibliothek: höchstens 2 GB, wie in der App
const MAX_MEMORY: usize = 2 << 30;
/// Zahlen im Ergebnis (Punkte, Normalen, Nummern): höchstens 64 Millionen
const MAX_NUMBERS: usize = 64_000_000;
/// länger rechnet es nicht
pub const MAX_TIME: Duration = Duration::from_secs(600);
/// Stapel der Bibliothek und des Threads
const WASM_STACK: usize = 8 << 20;
const THREAD_STACK: usize = 24 << 20;
/// so oft wird nach Abbruch und Zeit gesehen
const TICK: Duration = Duration::from_millis(50);
/// Feinheit der Dreiecke (STEP_PARAMS in meshImport.ts)
const LINEAR_DEFLECTION: f64 = 0.0005;
const ANGULAR_DEFLECTION: f64 = 0.1;

/// Warum es nicht ging
#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    /// keine lesbare STEP-Datei
    Read,
    /// gelesen, aber ohne Körper
    Empty,
    /// Bibliothek fehlt oder passt nicht (Text für die Konsole)
    Library(String),
    Cancelled,
    Time,
    /// zu viel Speicher oder abgestürzt
    Broken(String),
}

/// Ergebnis: alle Teile hintereinander
#[derive(Debug)]
pub struct Step {
    /// Dreiecke je Teil
    #[cfg_attr(not(test), allow(dead_code))]
    pub meshes: Vec<usize>,
    /// 9 Zahlen je Dreieck, wie cnc-step-worker.js sie zusammensetzt
    pub positions: Vec<f32>,
}

// ------------------------------------------------------------------ Werte, wie JavaScript sie hätte

#[derive(Clone, Copy, Debug, PartialEq)]
enum V {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    /// Nummer in `Host::strings`
    Str(u32),
    /// Nummer in `Host::objects`
    Obj(u32),
    /// die eingelesene Datei
    File,
    /// Aufräum-Liste eines Aufrufs (Adresse für free)
    Free(u32),
    /// `Object` (auch dessen `prototype`) und `Object.prototype.hasOwnProperty` (so fragt die Bibliothek, welche Einstellungen es gibt)
    Object,
    HasOwn,
}

enum Obj {
    Map(Vec<(u32, V)>),
    /// Feld nur mit Zahlen (Punkte, Nummern)
    Nums(Vec<f64>),
    List(Vec<V>),
}

/// Art eines angemeldeten C++-Typs (embind)
#[derive(Clone, Copy, Debug)]
enum Ty {
    Void,
    Bool,
    Int(u32, bool),
    Float(u32),
    Text,
    Emval,
    /// wird nur angemeldet, nicht benutzt
    Other,
}

struct Host {
    memory: Option<Memory>,
    malloc: Option<TypedFunc<i32, i32>>,
    free: Option<TypedFunc<i32, ()>>,
    file: Arc<Vec<u8>>,
    types: HashMap<u32, Ty>,
    /// öffentliche Funktionen: Name → (Aufrufer, Funktion)
    functions: HashMap<String, (u32, u32)>,
    /// Methoden-Aufrufer: Rückgabe, Parameter
    callers: Vec<(Ty, Vec<Ty>)>,
    /// Griffe: Wert und Zähler; die Nummer für C++ ist 2 × Platz
    handles: Vec<(V, u32)>,
    unused: Vec<u32>,
    strings: Vec<Arc<str>>,
    words: HashMap<Arc<str>, u32>,
    objects: Vec<Obj>,
    numbers: usize,
    started: Instant,
}

/// feste Griffe: frei, undefined, null, true, false
const FIXED: [V; 5] = [V::Undefined, V::Undefined, V::Null, V::Bool(true), V::Bool(false)];

impl Host {
    fn new(file: Arc<Vec<u8>>) -> Host {
        Host {
            memory: None,
            malloc: None,
            free: None,
            file,
            types: HashMap::new(),
            functions: HashMap::new(),
            callers: Vec::new(),
            handles: FIXED.iter().map(|v| (*v, 1)).collect(),
            unused: Vec::new(),
            strings: Vec::new(),
            words: HashMap::new(),
            objects: Vec::new(),
            numbers: 0,
            started: Instant::now(),
        }
    }
    /// Speicher-Verbrauch des Ergebnisses mitzählen
    fn count(&mut self, n: usize) -> Result<()> {
        self.numbers += n;
        if self.numbers > MAX_NUMBERS {
            bail!("result too big");
        }
        Ok(())
    }
    fn word(&mut self, s: &str) -> Result<V> {
        if let Some(n) = self.words.get(s) {
            return Ok(V::Str(*n));
        }
        self.count(8 + s.len() / 8)?;
        let a: Arc<str> = s.into();
        let n = self.strings.len() as u32;
        self.strings.push(a.clone());
        self.words.insert(a, n);
        Ok(V::Str(n))
    }
    fn object(&mut self, o: Obj) -> Result<V> {
        self.count(4)?;
        self.objects.push(o);
        Ok(V::Obj(self.objects.len() as u32 - 1))
    }
    /// Emval.toHandle
    fn handle(&mut self, v: V) -> Result<i32> {
        let n = match v {
            V::Undefined => 1,
            V::Null => 2,
            V::Bool(true) => 3,
            V::Bool(false) => 4,
            _ => match self.unused.pop() {
                Some(n) => {
                    self.handles[n as usize] = (v, 1);
                    n
                }
                None => {
                    self.count(1)?;
                    self.handles.push((v, 1));
                    self.handles.len() as u32 - 1
                }
            },
        };
        Ok(n as i32 * 2)
    }
    /// Emval.toValue
    fn value(&self, h: i32) -> Result<V> {
        match self.handles.get(h as u32 as usize / 2) {
            Some((v, n)) if h != 0 && *n > 0 => Ok(*v),
            _ => bail!("deleted handle {h}"),
        }
    }
    fn incref(&mut self, h: i32) {
        if let Some(x) = self.handles.get_mut(h as u32 as usize / 2).filter(|_| h > 9) {
            x.1 += 1;
        }
    }
    fn decref(&mut self, h: i32) {
        if let Some(x) = self.handles.get_mut(h as u32 as usize / 2).filter(|x| h > 9 && x.1 > 0) {
            x.1 -= 1;
            if x.1 == 0 {
                x.0 = V::Undefined;
                self.unused.push(h as u32 / 2);
            }
        }
    }
    fn ty(&self, raw: i32) -> Result<Ty> {
        match self.types.get(&(raw as u32)) {
            Some(t) => Ok(*t),
            None => bail!("unknown type {raw}"),
        }
    }
    fn prop(&self, o: V, key: V) -> Result<V> {
        Ok(match (o, key) {
            (V::File, V::Str(k)) if &*self.strings[k as usize] == "length" => V::Num(self.file.len() as f64),
            (V::File, V::Num(i)) => self.file.get(i as usize).map(|b| V::Num(*b as f64)).unwrap_or(V::Undefined),
            (V::Obj(n), k) => match (&self.objects[n as usize], k) {
                (Obj::Map(m), V::Str(k)) => m.iter().find(|x| x.0 == k).map(|x| x.1).unwrap_or(V::Undefined),
                (Obj::Nums(l), V::Num(i)) => l.get(i as usize).map(|x| V::Num(*x)).unwrap_or(V::Undefined),
                (Obj::List(l), V::Num(i)) => l.get(i as usize).copied().unwrap_or(V::Undefined),
                (Obj::Nums(l), V::Str(k)) if &*self.strings[k as usize] == "length" => V::Num(l.len() as f64),
                (Obj::List(l), V::Str(k)) if &*self.strings[k as usize] == "length" => V::Num(l.len() as f64),
                _ => V::Undefined,
            },
            (V::Object, V::Str(k)) => match &*self.strings[k as usize] {
                "prototype" => V::Object,
                "hasOwnProperty" => V::HasOwn,
                _ => V::Undefined,
            },
            (V::Undefined | V::Null, _) => bail!("property of undefined"),
            _ => V::Undefined,
        })
    }
    fn set_prop(&mut self, o: V, key: V, v: V) -> Result<()> {
        let V::Obj(n) = o else { bail!("set property") };
        self.count(1)?;
        let o = &mut self.objects[n as usize];
        match (&mut *o, key) {
            (Obj::Map(m), V::Str(k)) => match m.iter_mut().find(|x| x.0 == k) {
                Some(x) => x.1 = v,
                None => m.push((k, v)),
            },
            (Obj::Nums(l), V::Num(i)) => match v {
                V::Num(x) if i as usize == l.len() => l.push(x),
                V::Num(x) if (i as usize) < l.len() => l[i as usize] = x,
                // ein leeres Feld ist zuerst ein Zahlenfeld
                v if l.is_empty() && i == 0.0 => *o = Obj::List(vec![v]),
                _ => bail!("array with gaps"),
            },
            (Obj::List(l), V::Num(i)) => {
                if i as usize == l.len() {
                    l.push(v);
                } else if let Some(x) = l.get_mut(i as usize) {
                    *x = v;
                } else {
                    bail!("array with gaps");
                }
            }
            _ => bail!("set property"),
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ Speicher der Bibliothek

type C<'a> = Caller<'a, Host>;

fn mem(c: &C) -> Result<Memory> {
    match c.data().memory {
        Some(m) => Ok(m),
        None => bail!("no memory"),
    }
}
fn bytes<'a>(c: &'a C, p: i32, n: usize) -> Result<&'a [u8]> {
    let p = p as u32 as usize;
    match mem(c)?.data(c).get(p..p.saturating_add(n)) {
        Some(b) => Ok(b),
        None => bail!("address"),
    }
}
fn load<const N: usize>(c: &C, p: i32) -> Result<[u8; N]> {
    let mut b = [0; N];
    b.copy_from_slice(bytes(c, p, N)?);
    Ok(b)
}
fn u32_at(c: &C, p: i32) -> Result<u32> {
    Ok(u32::from_le_bytes(load(c, p)?))
}
fn store(c: &mut C, p: i32, b: &[u8]) -> Result<()> {
    let m = mem(c)?;
    let p = p as u32 as usize;
    match m.data_mut(c).get_mut(p..p.saturating_add(b.len())) {
        Some(x) => x.copy_from_slice(b),
        None => bail!("address"),
    }
    Ok(())
}
fn put(c: &mut C, p: i32, v: u32) -> Result<()> {
    store(c, p, &v.to_le_bytes())
}
/// Text bis zur 0
fn cstr(c: &C, p: i32) -> Result<String> {
    let d = mem(c)?.data(c);
    let Some(b) = d.get(p as u32 as usize..) else { bail!("address") };
    let n = b.iter().take(1 << 16).position(|x| *x == 0).unwrap_or(0);
    Ok(String::from_utf8_lossy(&b[..n]).into_owned())
}
fn free(c: &mut C, p: i32) -> Result<()> {
    match c.data().free.clone() {
        Some(f) => f.call(c, p),
        None => Ok(()),
    }
}

/// readValueFromPointer: Wert eines C++-Typs aus dem Speicher
fn read_value(c: &mut C, t: Ty, p: i32) -> Result<V> {
    Ok(match t {
        Ty::Void => V::Undefined,
        Ty::Bool => V::Bool(load::<1>(c, p)?[0] != 0),
        Ty::Int(1, true) => V::Num(load::<1>(c, p)?[0] as i8 as f64),
        Ty::Int(1, false) => V::Num(load::<1>(c, p)?[0] as f64),
        Ty::Int(2, true) => V::Num(i16::from_le_bytes(load(c, p)?) as f64),
        Ty::Int(2, false) => V::Num(u16::from_le_bytes(load(c, p)?) as f64),
        Ty::Int(_, true) => V::Num(u32_at(c, p)? as i32 as f64),
        Ty::Int(_, false) => V::Num(u32_at(c, p)? as f64),
        Ty::Float(4) => V::Num(f32::from_le_bytes(load(c, p)?) as f64),
        Ty::Float(_) => V::Num(f64::from_le_bytes(load(c, p)?)),
        Ty::Text => {
            // std::string: Länge, dann die Bytes; gehört danach uns
            let at = u32_at(c, p)? as i32;
            let n = u32_at(c, at)? as usize;
            let s = String::from_utf8_lossy(bytes(c, at.wrapping_add(4), n)?).into_owned();
            let v = c.data_mut().word(&s)?;
            free(c, at)?;
            v
        }
        Ty::Emval => {
            let h = u32_at(c, p)? as i32;
            let v = c.data().value(h)?;
            c.data_mut().decref(h);
            v
        }
        Ty::Other => bail!("type"),
    })
}

/// toWireType + emval_returnValue: Wert an C++ geben; was danach frei wird, kommt als Griff nach `free_at`
fn to_wire(c: &mut C, t: Ty, free_at: i32, v: V) -> Result<f64> {
    Ok(match (t, v) {
        (Ty::Void, _) => 0.0,
        (Ty::Bool, v) => f64::from(u8::from(!matches!(v, V::Undefined | V::Null | V::Bool(false)) && v != V::Num(0.0))),
        (Ty::Int(..) | Ty::Float(_), V::Num(x)) => x,
        (Ty::Int(..) | Ty::Float(_), V::Bool(x)) => f64::from(u8::from(x)),
        (Ty::Int(..) | Ty::Float(_), V::Null) => 0.0,
        (Ty::Emval, v) => c.data_mut().handle(v)? as f64,
        (Ty::Text, V::Str(n)) => {
            let s = c.data().strings[n as usize].clone();
            let Some(malloc) = c.data().malloc.clone() else { bail!("malloc") };
            let p = malloc.call(&mut *c, s.len() as i32 + 5)?;
            put(c, p, s.len() as u32)?;
            store(c, p.wrapping_add(4), s.as_bytes())?;
            store(c, p.wrapping_add(4 + s.len() as i32), &[0])?;
            let h = c.data_mut().handle(V::Free(p as u32))?;
            put(c, free_at, h as u32)?;
            p as u32 as f64
        }
        _ => bail!("cannot convert {v:?}"),
    })
}

// ------------------------------------------------------------------ Einsprünge der Bibliothek

/// Fehlernummern von emscripten
const ENOENT: i32 = -44;
const EBADF: i32 = 8;

/// Tage seit 1970 → Jahr, Monat (1…12), Tag
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn imports(l: &mut Linker<Host>) -> Result<()> {
    let m = "a";
    // --- Dateien: es gibt keine. Ausgaben der Bibliothek (Meldungen) werden verschluckt
    l.func_wrap(m, "M", |_: i32, _: i32| ENOENT)?; // chmod
    l.func_wrap(m, "N", |_: i32, _: i32, _: i32, _: i32| ENOENT)?; // faccessat
    l.func_wrap(m, "h", |_: i32, _: i32, _: i32| -EBADF)?; // fcntl64
    l.func_wrap(m, "I", |_: i32, _: i32| -EBADF)?; // fstat64
    l.func_wrap(m, "Q", |_: i32, _: i32, _: i32| -59)?; // ioctl: kein Terminal
    l.func_wrap(m, "F", |_: i32, _: i32| ENOENT)?; // lstat64
    l.func_wrap(m, "G", |_: i32, _: i32, _: i32, _: i32| ENOENT)?; // newfstatat
    l.func_wrap(m, "j", |_: i32, _: i32, _: i32, _: i32| ENOENT)?; // openat
    l.func_wrap(m, "B", |_: i32| ENOENT)?; // rmdir
    l.func_wrap(m, "H", |_: i32, _: i32| ENOENT)?; // stat64
    l.func_wrap(m, "C", |_: i32, _: i32, _: i32| ENOENT)?; // unlinkat
    l.func_wrap(m, "g", |_: i32| 0)?; // fd_close
    l.func_wrap(m, "P", |_: i32, _: i32, _: i32, _: i32| EBADF)?; // fd_read
    l.func_wrap(m, "v", |_: i32, _: i32, _: i32, _: i32, _: i32| EBADF)?; // fd_seek
    l.func_wrap(m, "l", |mut c: C, _fd: i32, iov: i32, n: i32, written: i32| -> Result<i32> {
        let mut sum = 0u32;
        for i in 0..n.clamp(0, 1024) {
            sum = sum.wrapping_add(u32_at(&c, iov.wrapping_add(i * 8 + 4))?);
        }
        put(&mut c, written, sum)?;
        Ok(0)
    })?; // fd_write
    l.func_wrap(m, "s", |_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32| -EBADF)?; // munmap
    l.func_wrap(m, "x", |_: i32| 0)?; // lookup_name: kein Netz

    // --- Zeit, Umgebung, Speicher, Ende
    l.func_wrap(m, "A", || -> Result<()> { bail!("abort") })?;
    l.func_wrap(m, "S", |code: i32| -> Result<()> { bail!("exit {code}") })?;
    l.func_wrap(m, "J", || 1)?; // Uhr läuft nur vorwärts
    l.func_wrap(m, "K", || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0))?;
    l.func_wrap(m, "t", |mut c: C, lo: i32, hi: i32, tm: i32| -> Result<()> {
        let t = (lo as u32 as i64) | ((hi as i64) << 32);
        let (days, s) = (t.div_euclid(86_400), t.rem_euclid(86_400));
        // vernünftige Jahre, sonst läuft die Rechnung über
        let days = days.clamp(-700_000, 100_000_000);
        let (y, mo, d) = civil(days);
        let first = days - (d - 1) - (1..mo).map(|k| days_in(y, k)).sum::<i64>();
        for (i, v) in [s % 60, s / 60 % 60, s / 3600, d, mo - 1, y - 1900, (days + 4).rem_euclid(7), days - first, 0, 0].iter().enumerate() {
            put(&mut c, tm.wrapping_add(i as i32 * 4), *v as i32 as u32)?;
        }
        Ok(())
    })?; // localtime (als UTC)
    l.func_wrap(m, "O", |mut c: C, zone: i32, day: i32, a: i32, b: i32| -> Result<()> {
        put(&mut c, zone, 0)?;
        put(&mut c, day, 0)?;
        store(&mut c, a, b"UTC\0")?;
        store(&mut c, b, b"UTC\0")
    })?; // tzset
    l.func_wrap(m, "D", |_: i32, _: i32| 0)?; // environ_get: leer
    l.func_wrap(m, "E", |mut c: C, n: i32, size: i32| -> Result<i32> {
        put(&mut c, n, 0)?;
        put(&mut c, size, 0)?;
        Ok(0)
    })?;
    l.func_wrap(m, "R", |mut c: C, _flags: i32, p: i32, n: i32| -> Result<i32> {
        if p != 0 && n > 0 {
            store(&mut c, p, &[0])?;
        }
        Ok(1)
    })?; // Aufruf-Liste: keine
    l.func_wrap(m, "z", || MAX_MEMORY as u32 as i32)?;
    l.func_wrap(m, "y", |mut c: C, want: i32| -> Result<i32> {
        // wie _emscripten_resize_heap: etwas mehr als verlangt, notfalls nur das Verlangte
        let m = mem(&c)?;
        let (old, want) = (m.data_size(&c), want as u32 as usize);
        if want > MAX_MEMORY {
            return Ok(0);
        }
        for part in [5, 10, 20] {
            let size = (old + old / part).min(want + 100_663_296).max(want).next_multiple_of(65_536).min(MAX_MEMORY);
            if m.grow(&mut c, (size.saturating_sub(old) / 65_536) as u64).is_ok() {
                return Ok(1);
            }
        }
        Ok(0)
    })?;
    l.func_wrap(m, "L", |mut c: C, to: i32, from: i32, n: i32| -> Result<()> {
        let (to, from, n) = (to as u32 as usize, from as u32 as usize, n as u32 as usize);
        let d = mem(&c)?.data_mut(&mut c);
        if to.max(from).saturating_add(n) > d.len() {
            bail!("address");
        }
        d.copy_within(from..from + n, to);
        Ok(())
    })?; // memcpy

    // --- embind: Typen und Funktionen anmelden
    l.func_wrap(m, "w", |_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32| {})?; // bigint: nicht gebraucht
    l.func_wrap(m, "V", |mut c: C, t: i32, _: i32, _: i32, _: i32| set_type(&mut c, t, Ty::Bool))?;
    l.func_wrap(m, "U", |mut c: C, t: i32| set_type(&mut c, t, Ty::Emval))?;
    l.func_wrap(m, "n", |mut c: C, t: i32, _: i32, size: i32| set_type(&mut c, t, Ty::Float(size as u32)))?;
    l.func_wrap(m, "b", |mut c: C, t: i32, _: i32, size: i32, min: i32, _: i32| set_type(&mut c, t, Ty::Int(size as u32, min != 0)))?;
    l.func_wrap(m, "a", |mut c: C, t: i32, _: i32, _: i32| set_type(&mut c, t, Ty::Other))?; // Felder im Speicher: nicht gebraucht
    l.func_wrap(m, "m", |mut c: C, t: i32, _: i32| set_type(&mut c, t, Ty::Text))?;
    l.func_wrap(m, "i", |mut c: C, t: i32, _: i32, _: i32| set_type(&mut c, t, Ty::Other))?; // std::wstring: nicht gebraucht
    l.func_wrap(m, "W", |mut c: C, t: i32, _: i32| set_type(&mut c, t, Ty::Void))?;
    l.func_wrap(m, "f", |mut c: C, name: i32, _n: i32, _types: i32, _sig: i32, invoker: i32, f: i32, _async: i32, _: i32| -> Result<()> {
        let s = cstr(&c, name)?;
        let s = s.split('(').next().unwrap_or("").trim().to_string();
        c.data_mut().functions.insert(s, (invoker as u32, f as u32));
        Ok(())
    })?;

    // --- Griffe auf JavaScript-Werte (emscripten::val)
    l.func_wrap(m, "e", |mut c: C, h: i32, t: i32, free_at: i32| -> Result<f64> {
        let (v, t) = (c.data().value(h)?, c.data().ty(t)?);
        to_wire(&mut c, t, free_at, v)
    })?; // as
    l.func_wrap(m, "q", |mut c: C, caller: i32, h: i32, name: i32, free_at: i32, args: i32| -> Result<f64> {
        let (o, name) = (c.data().value(h)?, cstr(&c, name)?);
        let Some((ret, types)) = c.data().callers.get(caller as u32 as usize).cloned() else { bail!("caller") };
        let mut a = Vec::new();
        for (i, t) in types.iter().enumerate() {
            a.push(read_value(&mut c, *t, args.wrapping_add(i as i32 * 8))?);
        }
        // nur das eine, was die Bibliothek aufruft: Object.prototype.hasOwnProperty.call(Einstellungen, Name)
        let (V::HasOwn, "call", &[V::Obj(o), V::Str(key)]) = (o, name.as_str(), a.as_slice()) else { bail!("method {name}") };
        let has = matches!(&c.data().objects[o as usize], Obj::Map(m) if m.iter().any(|x| x.0 == key));
        to_wire(&mut c, ret, free_at, V::Bool(has))
    })?; // call_method
    l.func_wrap(m, "T", |mut c: C, h: i32| c.data_mut().decref(h))?;
    l.func_wrap(m, "Y", |mut c: C, h: i32| c.data_mut().incref(h))?;
    l.func_wrap(m, "u", |mut c: C, name: i32| -> Result<i32> {
        match if name == 0 { String::new() } else { cstr(&c, name)? }.as_str() {
            "Object" => c.data_mut().handle(V::Object),
            other => bail!("global {other}"),
        }
    })?; // get_global
    l.func_wrap(m, "p", |mut c: C, n: i32, types: i32, _kind: i32| -> Result<i32> {
        let mut t = Vec::new();
        for i in 0..n.clamp(0, 32) {
            let raw = u32_at(&c, types.wrapping_add(i * 4))?;
            t.push(c.data().ty(raw as i32)?);
        }
        if t.is_empty() || c.data().callers.len() > 10_000 {
            bail!("caller");
        }
        let ret = t.remove(0);
        c.data_mut().callers.push((ret, t));
        Ok(c.data().callers.len() as i32 - 1)
    })?; // get_method_caller
    l.func_wrap(m, "k", |mut c: C, h: i32, key: i32| -> Result<i32> {
        let d = c.data_mut();
        let v = d.prop(d.value(h)?, d.value(key)?)?;
        d.handle(v)
    })?;
    l.func_wrap(m, "c", |mut c: C, h: i32, key: i32, v: i32| -> Result<()> {
        let d = c.data_mut();
        let (o, k, v) = (d.value(h)?, d.value(key)?, d.value(v)?);
        d.set_prop(o, k, v)
    })?;
    l.func_wrap(m, "X", |mut c: C| -> Result<i32> {
        let v = c.data_mut().object(Obj::Nums(Vec::new()))?;
        c.data_mut().handle(v)
    })?;
    l.func_wrap(m, "Z", |mut c: C| -> Result<i32> {
        let v = c.data_mut().object(Obj::Map(Vec::new()))?;
        c.data_mut().handle(v)
    })?;
    l.func_wrap(m, "r", |mut c: C, p: i32| -> Result<i32> {
        let s = cstr(&c, p)?;
        let v = c.data_mut().word(&s)?;
        c.data_mut().handle(v)
    })?; // new_cstring
    l.func_wrap(m, "o", |mut c: C, h: i32| -> Result<()> {
        if let V::Free(p) = c.data().value(h)? {
            free(&mut c, p as i32)?;
        }
        c.data_mut().decref(h);
        Ok(())
    })?; // run_destructors
    l.func_wrap(m, "d", |mut c: C, t: i32, p: i32| -> Result<i32> {
        let t = c.data().ty(t)?;
        let v = read_value(&mut c, t, p)?;
        c.data_mut().handle(v)
    })?; // take_value
    Ok(())
}

fn set_type(c: &mut C, raw: i32, t: Ty) {
    c.data_mut().types.entry(raw as u32).or_insert(t);
}

/// Tage im Monat
fn days_in(y: i64, m: i64) -> i64 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// ------------------------------------------------------------------ laufen lassen

/// übersetzte Bibliothek: bleibt nach der ersten STEP-Datei im Speicher
struct Library {
    engine: Engine,
    module: Module,
}

fn config() -> Config {
    let mut c = Config::new();
    c.epoch_interruption(true).max_wasm_stack(WASM_STACK).async_stack_size(WASM_STACK * 2);
    // keine eigenen Signal-Behandler im ganzen Programm: Grenzen prüft der übersetzte Code selbst
    c.signals_based_traps(false);
    c.collector(Collector::Copying);
    c
}

fn failed(e: impl std::fmt::Display) -> Fail {
    Fail::Library(format!("{e:#}"))
}

/// Prüfsumme über Bibliothek und fertigen Code
fn sum(wasm: &[u8], code: &[u8]) -> [u8; 32] {
    Sha256::new().chain_update(Sha256::digest(wasm)).chain_update(code).finalize().into()
}

/// Maschinencode für diesen Prozessor herstellen (einige Sekunden auf allen Kernen). Das Ergebnis kommt in `keep`
/// (Prüfsumme, dann der Code, ~50 MB), damit es nur beim ersten Mal so lange dauert; passt dort etwas nicht – andere
/// Bibliothek, anderes wasmtime, anderer Prozessor, Datei beschädigt –, wird neu übersetzt.
fn compile(wasm: &[u8], keep: Option<&Path>) -> Result<Library, Fail> {
    let engine = Engine::new(&config()).map_err(failed)?;
    let saved = keep.and_then(|p| std::fs::read(p).ok()).filter(|b| b.len() > 32 && b[..32] == sum(wasm, &b[32..]));
    // SAFETY: deserialize verlangt Code, den wasmtime selbst geschrieben hat. Er liegt im eigenen Ordner des Benutzers,
    // die Prüfsumme schließt beschädigte Dateien aus, Version, Einstellungen und Prozessor prüft wasmtime. Wer dort
    // absichtlich etwas hineinschreiben kann, kann auch das Programm selbst austauschen.
    if let Some(module) = saved.and_then(|b| unsafe { Module::deserialize(&engine, &b[32..]) }.ok()) {
        return Ok(Library { engine, module });
    }
    let new = crate::wasmeh::modernize(wasm).map_err(failed)?;
    // einen Kern für Fenster und Maschine frei lassen
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).max(1));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(cores).build().map_err(failed)?;
    let module = pool.install(|| Module::new(&engine, &new)).map_err(failed)?;
    if let (Some(p), Ok(code)) = (keep, module.serialize()) {
        // klappt das Merken nicht, dauert es nächstes Mal wieder länger – sonst nichts
        let _ = save(p, &sum(wasm, &code), &code);
    }
    Ok(Library { engine, module })
}

/// erst daneben schreiben, dann umbenennen: nie eine halbe Datei
fn save(p: &Path, sum: &[u8], code: &[u8]) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    let r = std::fs::write(&tmp, [sum, code].concat()).and_then(|_| std::fs::rename(&tmp, p));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// Die Bibliothek neben dem Programm, einmal übersetzt
fn library() -> Result<Arc<Library>, Fail> {
    static LIB: Mutex<Option<Arc<Library>>> = Mutex::new(None);
    let mut l = LIB.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = &*l {
        return Ok(l.clone());
    }
    let path = crate::fontlib::root().and_then(|f| f.parent()).ok_or_else(|| Fail::Library("public/occt".into()))?.join("occt/occt-import-js.wasm");
    let wasm = std::fs::read(&path).map_err(|e| Fail::Library(format!("occt-import-js.wasm: {e}")))?;
    // Tests schreiben nichts in den Datenordner
    let keep = if cfg!(test) { None } else { eframe::storage_dir(crate::gpu::APP_ID).map(|d| d.join("step-code.bin")) };
    let new = Arc::new(compile(&wasm, keep.as_deref())?);
    *l = Some(new.clone());
    Ok(new)
}

/// Dreiecke aus dem Ergebnis von ReadStepFile (flatten in meshImport.ts)
fn flatten(h: &mut Host, root: V) -> Result<Option<Step>> {
    let get = |h: &mut Host, o: V, path: &[&str]| -> Result<V> {
        let mut v = o;
        for k in path {
            let k = h.word(k)?;
            v = h.prop(v, k)?;
        }
        Ok(v)
    };
    if get(h, root, &["success"])? != V::Bool(true) {
        return Ok(None);
    }
    let mut out = Step { meshes: Vec::new(), positions: Vec::new() };
    let meshes = get(h, root, &["meshes"])?;
    let V::Num(n) = get(h, meshes, &["length"])? else { bail!("meshes") };
    for i in 0..n as usize {
        let m = h.prop(meshes, V::Num(i as f64))?;
        let p = get(h, m, &["attributes", "position", "array"])?;
        let ix = get(h, m, &["index", "array"])?;
        let (V::Obj(p), V::Obj(ix)) = (p, ix) else { bail!("mesh") };
        let (Obj::Nums(p), Obj::Nums(ix)) = (&h.objects[p as usize], &h.objects[ix as usize]) else { bail!("mesh") };
        out.positions.reserve(ix.len() * 3);
        for k in ix {
            let k = *k as usize * 3;
            let Some(q) = p.get(k..k + 3) else { bail!("index") };
            out.positions.extend(q.iter().map(|x| *x as f32));
        }
        out.meshes.push(ix.len() / 3);
    }
    Ok(Some(out))
}

fn export<P: wasmtime::WasmParams, R: wasmtime::WasmResults>(i: &Instance, s: &mut Store<Host>, name: &str) -> Result<TypedFunc<P, R>> {
    i.get_typed_func(s, name)
}

/// eine Datei umrechnen (blockiert; im eigenen Thread rufen, siehe `read`)
fn run(lib: &Library, file: Arc<Vec<u8>>, cancel: &Arc<AtomicBool>) -> Result<Option<Step>> {
    let mut s = Store::new(&lib.engine, Host::new(file));
    let stop = cancel.clone();
    s.set_epoch_deadline(1);
    s.epoch_deadline_callback(move |c| {
        if stop.load(Ordering::Relaxed) || c.data().started.elapsed() > MAX_TIME {
            bail!("stopped");
        }
        Ok(UpdateDeadline::Continue(1))
    });
    let mut l = Linker::new(&lib.engine);
    imports(&mut l)?;
    let inst = l.instantiate(&mut s, &lib.module)?;
    s.data_mut().memory = inst.get_memory(&mut s, "_");
    s.data_mut().malloc = Some(export(&inst, &mut s, "ca")?);
    s.data_mut().free = Some(export(&inst, &mut s, "da")?);
    let start: TypedFunc<(), ()> = export(&inst, &mut s, "$")?;
    start.call(&mut s, ())?;

    let Some(Extern::Table(table)) = inst.get_export(&mut s, "ba") else { bail!("table") };
    let Some((invoker, f)) = s.data().functions.get("ReadStepFile").copied() else { bail!("ReadStepFile") };
    let d = s.data_mut();
    // STEP_PARAMS
    let params = d.object(Obj::Map(Vec::new()))?;
    for (k, v) in [("linearUnit", Err("millimeter")), ("linearDeflectionType", Err("bounding_box_ratio")), ("linearDeflection", Ok(LINEAR_DEFLECTION)), ("angularDeflection", Ok(ANGULAR_DEFLECTION))] {
        let k = d.word(k)?;
        let v = match v {
            Ok(x) => V::Num(x),
            Err(t) => d.word(t)?,
        };
        d.set_prop(params, k, v)?;
    }
    let args = [f as i32, d.handle(V::File)?, d.handle(params)?];
    let h = call(&mut s, &table, invoker, &args)?;
    let root = s.data().value(h)?;
    flatten(s.data_mut(), root)
}

/// Funktion aus der Tabelle mit ganzen Zahlen rufen
fn call(s: &mut Store<Host>, table: &Table, f: u32, args: &[i32]) -> Result<i32> {
    let Some(Some(f)) = table.get(&mut *s, f as u64).and_then(|r| r.as_func().map(|f| f.copied())) else { bail!("table entry") };
    let args: Vec<Val> = args.iter().map(|a| Val::I32(*a)).collect();
    let mut out = [Val::I32(0)];
    f.call(&mut *s, &args, &mut out)?;
    match out[0] {
        Val::I32(h) => Ok(h),
        _ => bail!("result"),
    }
}

/// STEP lesen: rechnet in einem eigenen Thread und wartet darauf. `cancel` bricht ab (von einem anderen Thread aus)
pub fn read(file: Vec<u8>, cancel: &Arc<AtomicBool>) -> Result<Step, Fail> {
    let stop = cancel.clone();
    let work = move || {
        let lib = library()?;
        read_with(&lib, Arc::new(file), &stop)
    };
    let t = std::thread::Builder::new().name("step".into()).stack_size(THREAD_STACK).spawn(work);
    t.map_err(|e| Fail::Broken(e.to_string()))?.join().unwrap_or_else(|_| Err(Fail::Broken("panic".into())))
}

fn read_with(lib: &Library, file: Arc<Vec<u8>>, cancel: &Arc<AtomicBool>) -> Result<Step, Fail> {
    let t0 = Instant::now();
    let done = AtomicBool::new(false);
    let r = std::thread::scope(|sc| {
        // Taktgeber: damit die Rechnung regelmäßig nachsieht, ob sie aufhören soll
        let clock = sc.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                std::thread::park_timeout(TICK);
                lib.engine.increment_epoch();
            }
        });
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(lib, file, cancel)));
        done.store(true, Ordering::Relaxed);
        clock.thread().unpark();
        r
    });
    if cancel.load(Ordering::Relaxed) {
        return Err(Fail::Cancelled);
    }
    match r {
        Ok(Ok(Some(s))) if s.positions.is_empty() => Err(Fail::Empty),
        Ok(Ok(Some(s))) => Ok(s),
        Ok(Ok(None)) => Err(Fail::Read),
        Ok(Err(_)) if t0.elapsed() > MAX_TIME => Err(Fail::Time),
        // nur die Ursache, nicht die Liste der Aufrufe
        Ok(Err(e)) => Err(Fail::Broken(e.root_cause().to_string())),
        Err(_) => Err(Fail::Broken("panic".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn go() -> Arc<AtomicBool> {
        Arc::default()
    }
    fn twins() -> Vec<Value> {
        serde_json::from_str(include_str!("../tests/fixtures/step-twins.json")).unwrap()
    }
    fn text(v: &Value) -> Vec<u8> {
        v["text"].as_str().unwrap().as_bytes().to_vec()
    }

    /// dieselben Dateien wie mit occt-import-js.js in node: gleiche Teile, gleiche Dreiecke, jede Zahl Bit für Bit gleich
    #[test]
    fn same_triangles_as_the_app() {
        for t in twins() {
            let name = t["name"].as_str().unwrap();
            let want: Vec<usize> = t["meshes"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap() as usize).collect();
            let got = read(text(&t), &go());
            if t["thrown"] == true {
                assert!(matches!(got, Err(Fail::Broken(_))), "{name}: {got:?}");
                continue;
            }
            if t["ok"] == false {
                assert_eq!(got.err(), Some(Fail::Read), "{name}");
                continue;
            }
            if want.is_empty() {
                assert_eq!(got.err(), Some(Fail::Empty), "{name}");
                continue;
            }
            let got = got.unwrap();
            assert_eq!(got.meshes, want, "{name}");
            let bits: Vec<u32> = got.positions.iter().map(|x| x.to_bits()).collect();
            let first: Vec<u32> = t["first"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap() as u32).collect();
            assert_eq!(bits[..first.len()], first[..], "{name}");
            let hash = bits.iter().flat_map(|b| b.to_le_bytes()).fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
            assert_eq!(hash as u64, t["hash"].as_u64().unwrap(), "{name}");
        }
    }

    #[test]
    fn can_be_stopped() {
        library().unwrap();
        let all = twins();
        let ring = all.iter().find(|t| t["name"] == "ring").unwrap();
        let stop = go();
        let s = stop.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            s.store(true, Ordering::Relaxed);
            Instant::now()
        });
        assert_eq!(read(text(ring), &stop).err(), Some(Fail::Cancelled));
        assert!(t.join().unwrap().elapsed() < Duration::from_secs(5));
    }

    /// zerstörte Dateien: irgendein Ergebnis oder ein Fehler, aber kein Absturz – und danach geht die nächste Datei wieder
    #[test]
    fn broken_files_do_no_harm() {
        let all = twins();
        let good = text(&all[0]);
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..25 {
            let mut b = good.clone();
            for _ in 0..6 {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                let i = s as usize % b.len();
                b[i] = match s >> 60 {
                    0..=7 => b"0123456789.,#()$*'E-;"[(s >> 32) as usize % 21],
                    _ => (s >> 40) as u8,
                };
            }
            let _ = read(b, &go());
        }
        assert_eq!(read(good, &go()).unwrap().meshes, [520]);
    }

    /// gemerkter Code: einmal geschrieben, danach benutzt; beschädigt → neu übersetzt
    #[test]
    fn compiled_code_is_kept_and_checked() {
        // eine winzige Datei mit alter Ausnahme statt der großen Bibliothek
        let p = std::env::temp_dir().join(format!("cnc-craft-step-{}.bin", std::process::id()));
        let w = crate::wasmeh::tests::OLD;
        compile(w, Some(&p)).unwrap();
        let good = std::fs::read(&p).unwrap();
        assert_eq!(good[..32], sum(w, &good[32..]));
        compile(w, Some(&p)).unwrap();
        let mut bad = good.clone();
        let n = bad.len() / 2;
        bad[n] ^= 1;
        std::fs::write(&p, &bad).unwrap();
        compile(w, Some(&p)).unwrap();
        let again = std::fs::read(&p).unwrap();
        assert_eq!(again[..32], sum(w, &again[32..]));
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(11_016), (2000, 2, 29));
        assert_eq!(civil(-1), (1969, 12, 31));
    }
}
