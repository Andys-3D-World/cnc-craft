//! AUSNAHMEN IN WEBASSEMBLY-DATEIEN ÜBERSETZEN (für STEP, stepocct.rs)
//!
//! `public/occt/occt-import-js.wasm` ist mit der ALTEN Form der Wasm-Ausnahmen gebaut (`try` / `catch` / `catch_all` /
//! `rethrow` / `delegate`). Browser können beide Formen, wasmtime nur die neue (`try_table` / `throw_ref`). Dieses Modul
//! schreibt die Datei beim Laden um – die Datei auf der Platte bleibt, wie sie ist, und kann (LGPL) durch eine andere
//! Version ersetzt werden. Alles andere wird Byte für Byte übernommen.
//!
//! `try … catch $t A catch_all B end` wird zu
//! ```text
//! block $aus                        ;; Ziel für „br“ auf das alte try
//!   block $alle (result exnref)
//!     block $t (result …Werte… exnref)
//!       try_table (catch_ref $t $t) (catch_all_ref $alle) … end
//!       br $aus
//!     end
//!     local.set $e   A   br $aus
//!   end
//!   local.set $e     B
//! end
//! ```
//! `rethrow n` → `local.get $e  throw_ref`. `delegate n` fängt alles und wirft es erst im Rumpf des Ziels wieder
//! (Block um den Rumpf des Ziels, dahinter `throw_ref`).
//!
//! Dazu eine Beschleunigung (`fast_path`): OpenCascade prüft jeden Zugriff auf ein Feld in winzigen Funktionen „Nummer in
//! Ordnung? dann die Adresse, sonst Fehler werfen“. Weil darin ein `try` steht, sichert der übersetzte Code bei JEDEM
//! Aufruf alle Register – bei großen Modellen war das über die halbe Rechenzeit. Solche Funktionen werden geteilt: vorn
//! nur der schnelle Weg, das Ganze mit `try` als zweite Funktion, die im seltenen Fall von vorn anfängt.
use wasmtime::wasmparser::{self, BlockType, CompositeInnerType, Operator, Parser, Payload, TypeRef, ValType};

/// ganze Zahl ohne Vorzeichen (LEB128)
fn u(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// Typ-Nummer als Block-Typ (LEB128 mit Vorzeichen, hier nie negativ)
fn s33(out: &mut Vec<u8>, v: u32) {
    let mut v = v as i64;
    while v >= 0x40 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

const EXNREF: u8 = 0x69;
const BLOCK: u8 = 0x02;
const END: u8 = 0x0b;
const BR: u8 = 0x0c;
const THROW_REF: u8 = 0x0a;
/// `try_table` hat höchstens zwei Arten Fänger
const CATCH_REF: u8 = 0x01;
const CATCH_ALL_REF: u8 = 0x03;

/// Was ein `try` braucht (erster Durchlauf)
#[derive(Default, Clone)]
struct Try {
    /// Marken der `catch`
    tags: Vec<u32>,
    all: bool,
    /// endet mit `delegate`
    delegate: bool,
    /// ist Ziel eines `delegate`
    target: bool,
}

/// offener Block im zweiten Durchlauf
struct Frame {
    /// Tiefe (neu) des Sprungziels
    label: u32,
    kind: Kind,
}
enum Kind {
    Plain,
    /// nach dem letzten `end` noch das Ziel für `delegate` an den Aufrufer schließen
    Try { no: usize, left: usize, caught: bool, deleg: u32, exn: u32 },
}

struct Info {
    /// Parameter je Funktionstyp
    params: Vec<Vec<ValType>>,
    funcs: Vec<u32>,
    tags: Vec<u32>,
    /// Typ () → (Werte der Marke, exnref) je Marke
    tag_blocks: Vec<u32>,
    /// eingeführte Funktionen (stehen in der Zählung vorn)
    imported: u32,
}

/// Datei umschreiben; ohne alte Ausnahmen kommt sie unverändert zurück
pub fn modernize(wasm: &[u8]) -> Result<Vec<u8>, String> {
    let err = |e: wasmparser::BinaryReaderError| e.to_string();
    let parser = || {
        let mut p = Parser::new(0);
        p.set_features(wasmparser::WasmFeatures::all());
        p
    };
    let mut info = Info { params: Vec::new(), funcs: Vec::new(), tags: Vec::new(), tag_blocks: Vec::new(), imported: 0 };
    let mut types = 0..0;
    let mut n_types = 0;
    // geteilte Funktionen: kurzer Rumpf je Nummer; die ganze kommt hinten dazu
    let mut fast: Vec<Option<Vec<u8>>> = Vec::new();
    let mut slow: Vec<(u32, wasmparser::FunctionBody)> = Vec::new();
    for p in parser().parse_all(wasm) {
        match p.map_err(err)? {
            Payload::TypeSection(s) => {
                types = s.range();
                n_types = s.count();
                for g in s {
                    for t in g.map_err(err)?.into_types() {
                        let CompositeInnerType::Func(f) = &t.composite_type.inner else { return Err("wasm: type".into()) };
                        info.params.push(f.params().to_vec());
                    }
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    match i.map_err(err)?.ty {
                        TypeRef::Tag(t) => info.tags.push(t.func_type_idx),
                        TypeRef::Func(_) => info.imported += 1,
                        _ => {}
                    }
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    info.funcs.push(f.map_err(err)?);
                }
            }
            Payload::TagSection(s) => {
                for t in s {
                    info.tags.push(t.map_err(err)?.func_type_idx);
                }
            }
            Payload::CodeSectionEntry(f) => {
                let ty = *info.funcs.get(fast.len()).ok_or("wasm: code")?;
                let params = info.params.get(ty as usize).ok_or("wasm: type")?.len() as u32;
                let short = fast_path(wasm, &f, params, info.imported + (info.funcs.len() + slow.len()) as u32)?;
                if short.is_some() {
                    slow.push((ty, f));
                }
                fast.push(short);
            }
            _ => {}
        }
    }
    if info.params.len() != n_types as usize {
        return Err("wasm: rec types".into());
    }
    if info.tags.is_empty() {
        return Ok(wasm.to_vec());
    }
    // neue Typen hinten anhängen, die alten Nummern bleiben
    let mut sec = Vec::new();
    u(&mut sec, n_types + info.tags.len() as u32);
    sec.extend_from_slice(&wasm[types.start as usize + leb_len(wasm, types.start as usize)?..types.end as usize]);
    for (i, t) in info.tags.iter().enumerate() {
        let values = info.params.get(*t as usize).ok_or("wasm: tag type")?;
        sec.extend_from_slice(&[0x60, 0]);
        u(&mut sec, values.len() as u32 + 1);
        for v in values {
            sec.push(match v {
                ValType::I32 => 0x7f,
                ValType::I64 => 0x7e,
                ValType::F32 => 0x7d,
                ValType::F64 => 0x7c,
                _ => return Err("wasm: tag value".into()),
            });
        }
        sec.push(EXNREF);
        info.tag_blocks.push(n_types + i as u32);
    }

    let mut out = wasm[..8].to_vec();
    let section = |out: &mut Vec<u8>, id: u8, body: &[u8]| {
        out.push(id);
        u(out, body.len() as u32);
        out.extend_from_slice(body);
    };
    let mut code = Vec::new();
    let mut left = 0u32;
    let mut no = 0;
    for p in parser().parse_all(wasm) {
        match p.map_err(err)? {
            Payload::TypeSection(_) => section(&mut out, 1, &sec),
            Payload::FunctionSection(_) => {
                let all: Vec<u32> = info.funcs.iter().copied().chain(slow.iter().map(|x| x.0)).collect();
                let mut b = Vec::new();
                u(&mut b, all.len() as u32);
                all.iter().for_each(|t| u(&mut b, *t));
                section(&mut out, 3, &b);
            }
            Payload::CodeSectionStart { count, .. } => {
                code = Vec::with_capacity(wasm.len() * 5 / 4);
                u(&mut code, count + slow.len() as u32);
                left = count;
            }
            Payload::CodeSectionEntry(f) => {
                let ty = *info.funcs.get(no).ok_or("wasm: code")?;
                no += 1;
                let body = match fast[no - 1].take() {
                    Some(b) => b,
                    None => function(wasm, &info, ty, &f)?,
                };
                u(&mut code, body.len() as u32);
                code.extend_from_slice(&body);
                left -= 1;
                if left == 0 {
                    for (ty, f) in &slow {
                        let body = function(wasm, &info, *ty, f)?;
                        u(&mut code, body.len() as u32);
                        code.extend_from_slice(&body);
                    }
                    section(&mut out, 10, &code);
                    code = Vec::new();
                }
            }
            // eigene Abschnitte (Namen, Hersteller) braucht niemand
            Payload::CustomSection(_) => {}
            other => {
                if let Some((id, r)) = other.as_section() {
                    section(&mut out, id, &wasm[r.start as usize..r.end as usize]);
                }
            }
        }
    }
    Ok(out)
}

/// Länge der Zahl (LEB128) an dieser Stelle
fn leb_len(b: &[u8], at: usize) -> Result<usize, String> {
    b.iter().skip(at).take(5).position(|x| x & 0x80 == 0).map(|n| n + 1).ok_or_else(|| "wasm: leb".into())
}

/// Ziel eines `delegate`: das nächste äußere `try`, dessen Rumpf gerade läuft (None = der Aufrufer)
fn delegate_target<T>(stack: &[T], depth: u32, body_of: impl Fn(&T) -> Option<usize>) -> Option<usize> {
    let end = stack.len().checked_sub(depth as usize)?;
    stack[..end].iter().rev().find_map(body_of)
}

fn function(wasm: &[u8], info: &Info, ty: u32, f: &wasmparser::FunctionBody) -> Result<Vec<u8>, String> {
    let err = |e: wasmparser::BinaryReaderError| e.to_string();
    let whole = f.range();
    let whole = &wasm[whole.start as usize..whole.end as usize];

    // 1. Durchlauf: alle try mit ihren Fängern
    let mut tries: Vec<Try> = Vec::new();
    // (Nummer des try, läuft noch der Rumpf?)
    let mut open: Vec<Option<(usize, bool)>> = Vec::new();
    let mut to_caller = false;
    let mut deep = 0usize;
    let mut max_deep = 0usize;
    let mut r = f.get_operators_reader().map_err(err)?;
    while !r.eof() {
        match r.read().map_err(err)? {
            Operator::Try { .. } => {
                open.push(Some((tries.len(), true)));
                tries.push(Try::default());
                deep += 1;
                max_deep = max_deep.max(deep);
            }
            Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } | Operator::TryTable { .. } => open.push(None),
            Operator::Catch { tag_index } => {
                let Some(Some(t)) = open.last_mut() else { return Err("wasm: catch".into()) };
                t.1 = false;
                tries[t.0].tags.push(tag_index);
            }
            Operator::CatchAll => {
                let Some(Some(t)) = open.last_mut() else { return Err("wasm: catch_all".into()) };
                t.1 = false;
                tries[t.0].all = true;
            }
            Operator::Delegate { relative_depth } => {
                let Some(Some(t)) = open.pop() else { return Err("wasm: delegate".into()) };
                deep -= 1;
                tries[t.0].delegate = true;
                match delegate_target(&open, relative_depth, |x| x.filter(|x| x.1).map(|x| x.0)) {
                    Some(t) => tries[t].target = true,
                    None => to_caller = true,
                }
            }
            Operator::End => {
                if let Some(Some(_)) = open.pop() {
                    deep -= 1;
                }
            }
            _ => {}
        }
    }
    if tries.is_empty() {
        return Ok(whole.to_vec());
    }

    // 2. Durchlauf: neu schreiben. Örtliche Variablen: je Verschachtelung eine für die Ausnahme
    let mut out = Vec::with_capacity(whole.len() * 5 / 4);
    let mut locals = f.get_locals_reader().map_err(err)?;
    let groups = locals.get_count();
    let first = info.params.get(ty as usize).ok_or("wasm: type")?.len() as u32;
    let mut n_locals = first;
    for _ in 0..groups {
        n_locals += locals.read().map_err(err)?.0;
    }
    u(&mut out, groups + 1);
    let ops_at = locals.original_position() as usize;
    let start = f.range().start as usize;
    out.extend_from_slice(&wasm[start + leb_len(wasm, start)?..ops_at]);
    u(&mut out, max_deep as u32);
    out.push(EXNREF);

    // Tiefe = Anzahl offener neuer Blöcke (die Funktion selbst ist 0)
    let mut depth = 0u32;
    if to_caller {
        out.extend_from_slice(&[BLOCK, EXNREF]);
        depth += 1;
    }
    let mut stack: Vec<Frame> = Vec::new();
    let mut next_try = 0;
    let mut deep = 0u32;
    let br = |out: &mut Vec<u8>, depth: u32, label: u32| {
        out.push(BR);
        u(out, depth - label);
    };
    // Sprungziel: alte Tiefe → neue (None = die Funktion)
    let target = |stack: &[Frame], depth: u32, rel: u32| -> Result<u32, String> {
        let rel = rel as usize;
        if rel == stack.len() {
            return Ok(depth);
        }
        stack.len().checked_sub(rel + 1).map(|i| depth - stack[i].label).ok_or_else(|| "wasm: br".into())
    };
    let mut r = f.get_operators_reader().map_err(err)?;
    while !r.eof() {
        let at = r.original_position() as usize;
        let op = r.read().map_err(err)?;
        let raw = &wasm[at..r.original_position() as usize];
        match op {
            Operator::Try { blockty } => {
                // Byte-Form des Block-Typs; Typen mit Eingangswerten baut der Compiler hier nicht
                if let BlockType::FuncType(t) = blockty {
                    if info.params.get(t as usize).is_none_or(|p| !p.is_empty()) {
                        return Err("wasm: try with values".into());
                    }
                }
                let bt = &raw[1..];
                let no = next_try;
                next_try += 1;
                let t = &tries[no];
                let exn = n_locals + deep;
                deep += 1;
                out.push(BLOCK);
                out.extend_from_slice(bt);
                depth += 1;
                let label = depth;
                let mut catches: Vec<(Option<u32>, u32)> = Vec::new();
                if t.all || t.delegate {
                    out.extend_from_slice(&[BLOCK, EXNREF]);
                    depth += 1;
                    catches.push((None, depth));
                }
                for tag in t.tags.iter().rev() {
                    out.push(BLOCK);
                    s33(&mut out, *info.tag_blocks.get(*tag as usize).ok_or("wasm: tag")?);
                    depth += 1;
                    catches.push((Some(*tag), depth));
                }
                catches.reverse();
                out.extend_from_slice(&[0x1f]);
                out.extend_from_slice(bt);
                u(&mut out, catches.len() as u32);
                // Ziele zählen außerhalb des try_table (Tiefe 0 = der Block direkt darum)
                for (tag, l) in &catches {
                    match tag {
                        Some(t) => {
                            out.push(CATCH_REF);
                            u(&mut out, *t);
                        }
                        None => out.push(CATCH_ALL_REF),
                    }
                    u(&mut out, depth - l);
                }
                depth += 1;
                let mut deleg = 0;
                if t.target {
                    out.extend_from_slice(&[BLOCK, EXNREF]);
                    depth += 1;
                    deleg = depth;
                }
                stack.push(Frame { label, kind: Kind::Try { no, left: t.tags.len() + usize::from(t.all), caught: false, deleg, exn } });
            }
            Operator::Catch { .. } | Operator::CatchAll => {
                let Some(Frame { label, kind: Kind::Try { left, caught, deleg, exn, .. } }) = stack.last_mut() else { return Err("wasm: catch".into()) };
                if !*caught {
                    body_end(&mut out, &mut depth, *label, *deleg);
                } else {
                    br(&mut out, depth, *label);
                }
                *caught = true;
                *left -= 1;
                // Block dieses Fängers zu: auf dem Stapel liegen Werte und Ausnahme
                out.push(END);
                depth -= 1;
                out.push(0x21);
                u(&mut out, *exn);
            }
            Operator::Rethrow { relative_depth } => {
                let f = stack.len().checked_sub(relative_depth as usize + 1).map(|i| &stack[i]);
                let Some(Frame { kind: Kind::Try { caught: true, exn, .. }, .. }) = f else { return Err("wasm: rethrow".into()) };
                out.push(0x20);
                u(&mut out, *exn);
                out.push(THROW_REF);
            }
            Operator::Delegate { relative_depth } => {
                let Some(Frame { label, kind: Kind::Try { deleg, .. } }) = stack.pop() else { return Err("wasm: delegate".into()) };
                deep -= 1;
                body_end(&mut out, &mut depth, label, deleg);
                out.push(END);
                depth -= 1;
                // Ausnahme liegt auf dem Stapel: in den Rumpf des Ziels springen, dort fliegt sie weiter
                let to = delegate_target(&stack, relative_depth, |f| match f.kind {
                    Kind::Try { no, caught: false, .. } => Some(no),
                    _ => None,
                });
                let to = match to {
                    Some(n) => stack.iter().find_map(|f| match f.kind {
                        Kind::Try { no, deleg, .. } if no == n => Some(deleg),
                        _ => None,
                    }),
                    None => Some(1),
                };
                br(&mut out, depth, to.filter(|l| *l > 0).ok_or("wasm: delegate target")?);
                out.push(END);
                depth -= 1;
            }
            Operator::End => {
                match stack.pop() {
                    // Ende der Funktion
                    None => {
                        if to_caller {
                            out.extend_from_slice(&[0x0f, END, THROW_REF]);
                        }
                        out.push(END);
                        continue;
                    }
                    Some(Frame { label, kind: Kind::Try { caught, deleg, .. } }) => {
                        deep -= 1;
                        if !caught {
                            // try ohne Fänger
                            body_end(&mut out, &mut depth, label, deleg);
                        }
                    }
                    Some(_) => {}
                }
                out.push(END);
                depth -= 1;
            }
            Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } => {
                out.extend_from_slice(raw);
                depth += 1;
                stack.push(Frame { label: depth, kind: Kind::Plain });
            }
            Operator::Br { relative_depth } | Operator::BrIf { relative_depth } => {
                out.push(raw[0]);
                u(&mut out, target(&stack, depth, relative_depth)?);
            }
            Operator::BrTable { targets } => {
                out.push(raw[0]);
                u(&mut out, targets.len());
                for t in targets.targets() {
                    u(&mut out, target(&stack, depth, t.map_err(err)?)?);
                }
                u(&mut out, target(&stack, depth, targets.default())?);
            }
            Operator::TryTable { .. } | Operator::BrOnNull { .. } | Operator::BrOnNonNull { .. } | Operator::BrOnCast { .. } | Operator::BrOnCastFail { .. } => {
                return Err("wasm: mixed exceptions".into());
            }
            _ => out.extend_from_slice(raw),
        }
    }
    Ok(out)
}

/// Kurzer Rumpf ohne `try` (None = lohnt oder geht nicht): statt jedes äußeren `try` steht „ruf die ganze Funktion
/// `whole` mit denselben Werten und gib ihr Ergebnis zurück“. Das ist nur dann dasselbe, wenn davor nichts verändert wurde:
/// vor dem letzten `try` sind deshalb nur Rechnen, Lesen und Sprünge nach vorn erlaubt, und die Parameter bleiben, wie sie sind.
fn fast_path(wasm: &[u8], f: &wasmparser::FunctionBody, params: u32, whole: u32) -> Result<Option<Vec<u8>>, String> {
    let err = |e: wasmparser::BinaryReaderError| e.to_string();
    let mut r = f.get_operators_reader().map_err(err)?;
    let start = f.range().start as usize;
    let mut out = wasm[start..r.original_position() as usize].to_vec();
    // Tiefe im weggelassenen try (0 = draußen)
    let mut skip = 0u32;
    let (mut tries, mut choice, mut pure) = (0, false, true);
    while !r.eof() {
        let at = r.original_position() as usize;
        let op = r.read().map_err(err)?;
        if skip > 0 {
            match op {
                Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } | Operator::Try { .. } | Operator::TryTable { .. } => skip += 1,
                Operator::End | Operator::Delegate { .. } => skip -= 1,
                _ => {}
            }
            continue;
        }
        let raw = &wasm[at..r.original_position() as usize];
        match op {
            Operator::Try { .. } => {
                if !pure || !choice {
                    return Ok(None);
                }
                tries += 1;
                skip = 1;
                for i in 0..params {
                    out.push(0x20);
                    u(&mut out, i);
                }
                out.push(0x10);
                u(&mut out, whole);
                out.push(0x0f);
                continue;
            }
            Operator::If { .. } | Operator::BrIf { .. } | Operator::BrTable { .. } => choice = true,
            Operator::LocalSet { local_index } | Operator::LocalTee { local_index } => pure &= local_index >= params,
            // unreachable nop block else end br return drop select local.get global.get, Lesen, Zahlen, Rechnen
            _ => pure &= matches!(raw[0], 0x00..=0x02 | 0x05 | 0x0b | 0x0c | 0x0f | 0x1a | 0x1b | 0x20 | 0x23 | 0x28..=0x35 | 0x41..=0xc4),
        }
        out.extend_from_slice(raw);
    }
    Ok((tries > 0).then_some(out))
}

/// Rumpf eines try schließen: (Block für delegate + throw_ref), try_table, danach zum Ende des alten try springen
fn body_end(out: &mut Vec<u8>, depth: &mut u32, label: u32, deleg: u32) {
    if deleg > 0 {
        // normal fertig: mit den Werten ans Ende; sonst liegt eine weitergereichte Ausnahme da
        out.push(BR);
        u(out, *depth - label);
        out.extend_from_slice(&[END, THROW_REF]);
        *depth -= 1;
    }
    out.push(END);
    *depth -= 1;
    out.push(BR);
    u(out, *depth - label);
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use wasmtime::{Config, Engine, Instance, Module, Store};

    /// kleines Modul mit allen alten Formen, sechs Funktionen a…f (i32) → i32; sie rufen eine, die bei 0 die 100 liefert, bei
    /// 1 die Marke 0 mit 7 wirft und bei 2 die Marke 1 mit 9:
    /// a try/catch/catch_all · b rethrow aus einem Block · c delegate über ein try hinweg · d delegate zum Aufrufer · e Sprünge
    /// f schneller Weg ohne try (fast_path)
    pub const OLD: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x0a, 0x02, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x60, 0x01, 0x7f, 0x00, 0x03, 0x09, 0x08, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0d, 0x05, 0x02, 0x00, 0x01, 0x00, 0x01, 0x07, 0x19, 0x06, 0x01, 0x61, 0x00, 0x01, 0x01, 0x62, 0x00,
        0x02, 0x01, 0x63, 0x00, 0x03, 0x01, 0x64, 0x00, 0x05, 0x01, 0x65, 0x00, 0x06, 0x01, 0x66, 0x00, 0x07, 0x0a, 0xc8, 0x01, 0x08, 0x1c, 0x00, 0x20,
        0x00, 0x45, 0x04, 0x40, 0x41, 0xe4, 0x00, 0x0f, 0x0b, 0x20, 0x00, 0x41, 0x01, 0x46, 0x04, 0x40, 0x41, 0x07, 0x08, 0x00, 0x0b, 0x41, 0x09, 0x08,
        0x01, 0x0b, 0x12, 0x00, 0x06, 0x7f, 0x20, 0x00, 0x10, 0x00, 0x07, 0x00, 0x41, 0xe8, 0x07, 0x6a, 0x19, 0x41, 0x7f, 0x0b, 0x0b, 0x18, 0x00, 0x06,
        0x7f, 0x06, 0x7f, 0x20, 0x00, 0x10, 0x00, 0x19, 0x02, 0x40, 0x09, 0x01, 0x0b, 0x00, 0x0b, 0x07, 0x00, 0x19, 0x41, 0x7b, 0x0b, 0x0b, 0x1c, 0x00,
        0x06, 0x7f, 0x06, 0x7f, 0x06, 0x7f, 0x20, 0x00, 0x10, 0x00, 0x18, 0x01, 0x19, 0x41, 0xb3, 0x7f, 0x0b, 0x07, 0x00, 0x41, 0x01, 0x6a, 0x19, 0x41,
        0x7d, 0x0b, 0x0b, 0x11, 0x00, 0x06, 0x7f, 0x06, 0x7f, 0x20, 0x00, 0x10, 0x00, 0x18, 0x01, 0x19, 0x41, 0xb3, 0x7f, 0x0b, 0x0b, 0x11, 0x00, 0x06,
        0x7f, 0x20, 0x00, 0x10, 0x04, 0x07, 0x00, 0x41, 0x02, 0x6a, 0x19, 0x41, 0x7c, 0x0b, 0x0b, 0x1a, 0x00, 0x02, 0x7f, 0x06, 0x7f, 0x20, 0x00, 0x10,
        0x00, 0x0c, 0x01, 0x07, 0x00, 0x0c, 0x00, 0x19, 0x41, 0x05, 0x0c, 0x01, 0x0b, 0x41, 0x32, 0x6a, 0x0b, 0x0b, 0x21, 0x00, 0x20, 0x00, 0x45, 0x04,
        0x40, 0x41, 0x0b, 0x0f, 0x0b, 0x06, 0x7f, 0x20, 0x00, 0x10, 0x00, 0x07, 0x00, 0x41, 0x03, 0x6a, 0x19, 0x41, 0x77, 0x0b, 0x21, 0x00, 0x20, 0x00,
        0x41, 0x01, 0x6a, 0x0b,
    ];

    #[test]
    fn old_exceptions_behave_as_in_the_browser() {
        let mut c = Config::new();
        c.signals_based_traps(false);
        let e = Engine::new(&c).unwrap();
        let m = Module::new(&e, modernize(OLD).unwrap()).unwrap();
        let mut s = Store::new(&e, ());
        let i = Instance::new(&mut s, &m, &[]).unwrap();
        // so rechnet node (V8) das Original
        let want = [[100, 1007, -1], [100, 7, -5], [100, 8, -3], [100, 9, -4], [100, 57, 5], [11, 11, -8]];
        for (f, w) in ["a", "b", "c", "d", "e", "f"].iter().zip(want) {
            let f = i.get_typed_func::<i32, i32>(&mut s, f).unwrap();
            assert_eq!([0, 1, 2].map(|x| f.call(&mut s, x).unwrap()), w);
        }
    }

    #[test]
    fn damaged_files_are_errors() {
        for n in [0, 4, 9, 30, OLD.len() - 1] {
            assert!(modernize(&OLD[..n]).is_err(), "{n}");
        }
        for i in 8..OLD.len() {
            let mut b = OLD.to_vec();
            b[i] = b[i].wrapping_add(0x55);
            let _ = modernize(&b);
        }
    }
}
