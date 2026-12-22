//! CALCULATING MACROS: variables and expressions in macro lines (pure functions, no machine access – macrun.rs runs them).
//!
//!   %wait                     wait until the machine stands still
//!   %x0 = posx, y0 = posy     remember values (until the machine is disconnected)
//!   G0 X[x0 + 10] Y[y0]       a calculation in square brackets becomes a number
//!
//! Round brackets are comments in G-code, so calculations only use square ones: `[[posx + 10] / 2]`, `min[1, 2]`.
//! Positions are in millimetres: posx posy posz posa posb posc (from the zero point), mposx … (machine position).
//!
//! Left alone, because the controller itself reads them: lines starting with `$` (except `$J=`) or `[` (`[ESP…]`), and lines
//! with `#` or an o-word (the parameters and loops of FluidNC, grblHAL and LinuxCNC).
use std::collections::HashMap;

/// GRBL takes at most 80 characters per line
const LINE_MAX: usize = 79;
const DEPTH_MAX: u32 = 20;

#[derive(Debug, Clone, PartialEq)]
pub enum CalcErr {
    Syntax,
    Unknown(String),
    Math,
    Long,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// send exactly like this
    Plain,
    /// wait for standstill
    Wait,
    /// remember: (name, expression) in this order
    Set(Vec<(String, String)>),
    /// calculate the square brackets, then send
    Fill,
}

const FUNCS: [&str; 10] = ["abs", "min", "max", "round", "floor", "ceil", "sqrt", "sin", "cos", "tan"];
const AXES: &str = "xyzabc";

/// posx … posc / mposx … mposc → (machine position?, axis 0–5)
pub fn position(name: &str) -> Option<(bool, usize)> {
    let (machine, rest) = match name.strip_prefix("mpos") {
        Some(r) => (true, r),
        None => (false, name.strip_prefix("pos")?),
    };
    if rest.len() != 1 {
        return None;
    }
    AXES.find(rest).map(|i| (machine, i))
}

fn name_ok(n: &str) -> bool {
    let mut c = n.chars();
    matches!(c.next(), Some(f) if f.is_ascii_lowercase() || f == '_')
        && n.len() <= 24
        && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_')
}
fn reserved(n: &str) -> bool {
    n == "wait" || n == "pi" || position(n).is_some() || FUNCS.contains(&n)
}

/// What to do with a line (as macroLines gives it: trimmed, no comments)
pub fn step(line: &str) -> Result<Step, CalcErr> {
    let l = line.trim();
    if let Some(r) = l.strip_prefix('%') {
        let r = r.trim().to_ascii_lowercase();
        if r.is_empty() {
            return Ok(Step::Plain); // the % at the start and end of a program
        }
        if r == "wait" {
            return Ok(Step::Wait);
        }
        let mut out = vec![];
        for part in split_top(&r) {
            let (n, e) = part.split_once('=').ok_or(CalcErr::Syntax)?;
            let (n, e) = (n.trim(), e.trim());
            if !name_ok(n) || reserved(n) || e.is_empty() {
                return Err(CalcErr::Syntax);
            }
            out.push((n.to_string(), e.to_string()));
        }
        return Ok(Step::Set(out));
    }
    let own = l.starts_with('[') || l.contains('#') || (l.starts_with('$') && !l.to_ascii_uppercase().starts_with("$J=")) || l.starts_with(['o', 'O']);
    Ok(if own || !l.contains('[') { Step::Plain } else { Step::Fill })
}

/// commas outside brackets
fn split_top(s: &str) -> Vec<&str> {
    let (mut v, mut depth, mut from) = (vec![], 0i32, 0);
    for (i, c) in s.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            ',' if depth == 0 => {
                v.push(&s[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    v.push(&s[from..]);
    v
}

/// the parts of a line: (text before, expression) … and the rest
fn pieces(line: &str) -> Result<(Vec<(String, String)>, String), CalcErr> {
    let (mut v, mut text, mut ex, mut depth) = (vec![], String::new(), String::new(), 0);
    for c in line.chars() {
        match c {
            '[' => {
                if depth > 0 {
                    ex.push(c);
                }
                depth += 1;
            }
            ']' => {
                depth -= 1;
                match depth {
                    0 => v.push((std::mem::take(&mut text), std::mem::take(&mut ex).to_ascii_lowercase())),
                    d if d < 0 => return Err(CalcErr::Syntax),
                    _ => ex.push(c),
                }
            }
            _ if depth > 0 => ex.push(c),
            _ => text.push(c),
        }
    }
    if depth != 0 {
        return Err(CalcErr::Syntax);
    }
    Ok((v, text))
}

/// Does the line read the position? (then the machine has to stand still first)
pub fn reads_position(line: &str) -> bool {
    let exprs: Vec<String> = match step(line) {
        Ok(Step::Set(v)) => v.into_iter().map(|x| x.1).collect(),
        Ok(Step::Fill) => pieces(line).map(|p| p.0.into_iter().map(|x| x.1).collect()).unwrap_or_default(),
        _ => return false,
    };
    exprs.iter().any(|e| e.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| position(w).is_some()))
}

/// Can the line be read at all? (for the editor, values are not known yet)
pub fn check(line: &str) -> Result<(), CalcErr> {
    // only the reading counts here – a division by zero depends on the values
    let one = |e: &str| match eval(e, &|_| Some(1.0)) {
        Err(CalcErr::Math) | Ok(_) => Ok(()),
        Err(x) => Err(x),
    };
    match step(line)? {
        Step::Plain | Step::Wait => Ok(()),
        Step::Set(v) => v.iter().try_for_each(|(_, e)| one(e)),
        Step::Fill => pieces(line)?.0.iter().try_for_each(|(_, e)| one(e)),
    }
}

/// Replace the square brackets by their values
pub fn fill(line: &str, look: &dyn Fn(&str) -> Option<f64>) -> Result<String, CalcErr> {
    let (parts, rest) = pieces(line)?;
    let mut s = String::new();
    for (text, e) in parts {
        s.push_str(&text);
        s.push_str(&number(eval(&e, look)?)?);
    }
    s.push_str(&rest);
    if s.len() > LINE_MAX {
        return Err(CalcErr::Long);
    }
    Ok(s)
}

/// A number for G-code: at most 4 decimals, never 1e-7 or -0
pub fn number(v: f64) -> Result<String, CalcErr> {
    if !v.is_finite() || v.abs() > 1e7 {
        return Err(CalcErr::Math);
    }
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    Ok(if s == "-0" || s.is_empty() { "0".into() } else { s.into() })
}

/// Calculate. `look` gives variables and positions.
pub fn eval(e: &str, look: &dyn Fn(&str) -> Option<f64>) -> Result<f64, CalcErr> {
    let e = e.to_ascii_lowercase();
    let mut p = Parser { s: e.as_bytes(), i: 0, look, depth: 0 };
    let v = p.sum()?;
    p.skip();
    if p.i != p.s.len() {
        return Err(CalcErr::Syntax);
    }
    if v.is_finite() {
        Ok(v)
    } else {
        Err(CalcErr::Math)
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    look: &'a dyn Fn(&str) -> Option<f64>,
    depth: u32,
}
impl Parser<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> u8 {
        self.skip();
        self.s.get(self.i).copied().unwrap_or(0)
    }
    fn eat(&mut self, c: u8) -> bool {
        let hit = self.peek() == c;
        if hit {
            self.i += 1;
        }
        hit
    }
    fn sum(&mut self) -> Result<f64, CalcErr> {
        let mut v = self.product()?;
        loop {
            if self.eat(b'+') {
                v += self.product()?;
            } else if self.eat(b'-') {
                v -= self.product()?;
            } else {
                return Ok(v);
            }
        }
    }
    fn product(&mut self) -> Result<f64, CalcErr> {
        let mut v = self.sign()?;
        loop {
            if self.eat(b'*') {
                v *= self.sign()?;
            } else if self.eat(b'/') {
                let d = self.sign()?;
                if d == 0.0 {
                    return Err(CalcErr::Math);
                }
                v /= d;
            } else {
                return Ok(v);
            }
        }
    }
    fn sign(&mut self) -> Result<f64, CalcErr> {
        self.depth += 1;
        if self.depth > DEPTH_MAX {
            return Err(CalcErr::Syntax);
        }
        let r = if self.eat(b'-') {
            self.sign().map(|v| -v)
        } else if self.eat(b'+') {
            self.sign()
        } else {
            self.power()
        };
        self.depth -= 1;
        r
    }
    fn power(&mut self) -> Result<f64, CalcErr> {
        let b = self.atom()?;
        if self.eat(b'^') {
            return Ok(b.powf(self.sign()?));
        }
        Ok(b)
    }
    fn atom(&mut self) -> Result<f64, CalcErr> {
        let c = self.peek();
        if c == b'[' {
            self.i += 1;
            let v = self.sum()?;
            return if self.eat(b']') { Ok(v) } else { Err(CalcErr::Syntax) };
        }
        let from = self.i;
        if c.is_ascii_digit() || c == b'.' {
            while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
                self.i += 1;
            }
            return self.text(from).parse().map_err(|_| CalcErr::Syntax);
        }
        if c.is_ascii_lowercase() || c == b'_' {
            while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
                self.i += 1;
            }
            let name = self.text(from).to_string();
            if FUNCS.contains(&name.as_str()) {
                return self.func(&name);
            }
            if name == "pi" {
                return Ok(std::f64::consts::PI);
            }
            return (self.look)(&name).ok_or(CalcErr::Unknown(name));
        }
        Err(CalcErr::Syntax)
    }
    fn text(&self, from: usize) -> &str {
        std::str::from_utf8(&self.s[from..self.i]).unwrap_or("")
    }
    fn func(&mut self, name: &str) -> Result<f64, CalcErr> {
        if !self.eat(b'[') {
            return Err(CalcErr::Syntax);
        }
        let mut a = vec![self.sum()?];
        while self.eat(b',') {
            a.push(self.sum()?);
        }
        if !self.eat(b']') || (a.len() > 1 && name != "min" && name != "max") {
            return Err(CalcErr::Syntax);
        }
        let x = a[0];
        Ok(match name {
            "abs" => x.abs(),
            "min" => a.into_iter().fold(f64::INFINITY, f64::min),
            "max" => a.into_iter().fold(f64::NEG_INFINITY, f64::max),
            "round" => x.round(),
            "floor" => x.floor(),
            "ceil" => x.ceil(),
            "sqrt" if x < 0.0 => return Err(CalcErr::Math),
            "sqrt" => x.sqrt(),
            "sin" => x.to_radians().sin(),
            "cos" => x.to_radians().cos(),
            _ => x.to_radians().tan(),
        })
    }
}

/// Remembered values of one machine
pub type Vars = HashMap<String, f64>;

// ---------------------------------------------------------------- may it run without asking?

/// Lines that move nothing and switch nothing on: a macro made only of these may run by itself after an event (macroev.rs).
/// Everything not listed here counts as "could move" – an unknown word is never harmless.
pub fn harmless(line: &str) -> bool {
    let l = line.trim().to_ascii_uppercase();
    if matches!(step(&l), Ok(Step::Set(_)) | Ok(Step::Wait)) {
        return true;
    }
    if matches!(l.as_str(), "$G" | "$I" | "$#" | "$$" | "$N" | "%") {
        return true;
    }
    const OK: [&str; 21] = [
        "G17", "G18", "G19", "G20", "G21", "G40", "G49", "G54", "G55", "G56", "G57", "G58", "G59", "G80", "G90", "G91", "G94", "M5", "M05", "M9", "M09",
    ];
    // G-code may be written without spaces: split before every letter
    let mut words: Vec<String> = vec![];
    for c in l.chars().filter(|c| !c.is_whitespace()) {
        if c.is_ascii_alphabetic() || words.is_empty() {
            words.push(String::new());
        }
        if let Some(w) = words.last_mut() {
            w.push(c);
        }
    }
    !words.is_empty() && words.iter().all(|w| OK.contains(&w.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(n: &str) -> Option<f64> {
        match n {
            "posx" => Some(12.5),
            "posz" => Some(-3.0),
            "a1" => Some(2.0),
            _ => None,
        }
    }
    fn ev(e: &str) -> Result<f64, CalcErr> {
        eval(e, &look)
    }

    #[test]
    fn plain_lines_stay_as_they_are() {
        for l in ["G53 G0 Z0", "$H", "[ESP401]P=53 T=S V=a[b", "$Sta/Password=x[1]", "#<a>=[1+2]", "o100 if [#1 GT 2]", "G1 X[#<a>+1]", "%", "M3 S1000"] {
            assert_eq!(step(l), Ok(Step::Plain), "{l}");
            assert_eq!(check(l), Ok(()), "{l}");
        }
    }

    #[test]
    fn arithmetic() {
        assert_eq!(ev("1 + 2*3"), Ok(7.0));
        assert_eq!(ev("[1+2]*3"), Ok(9.0));
        assert_eq!(ev("-posx/2"), Ok(-6.25));
        assert_eq!(ev("2^3^1"), Ok(8.0));
        assert_eq!(ev("-2^2"), Ok(-4.0));
        assert_eq!(ev("2*-3"), Ok(-6.0));
        assert_eq!(ev("MAX[posx, 20, a1]"), Ok(20.0));
        assert_eq!(ev("abs[posz]"), Ok(3.0));
        assert!((ev("sin[30]").unwrap() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn errors() {
        for e in ["", "1 +", "[1", "1]", "(1)", "1..2", "abs", "abs[1,2]", "1 2", "é", "&"] {
            assert_eq!(ev(e), Err(CalcErr::Syntax), "{e}");
        }
        assert_eq!(ev("gibtsnicht"), Err(CalcErr::Unknown("gibtsnicht".into())));
        assert_eq!(ev("1/[a1-2]"), Err(CalcErr::Math));
        assert_eq!(ev("sqrt[-1]"), Err(CalcErr::Math));
        assert_eq!(ev(&"[".repeat(500)), Err(CalcErr::Syntax));
        assert_eq!(ev(&"-".repeat(500)), Err(CalcErr::Syntax));
    }

    #[test]
    fn filling_a_line() {
        assert_eq!(fill("G0 X[posx+10] Y[[posx-posz]/2]", &look), Ok("G0 X22.5 Y7.75".into()));
        assert_eq!(fill("$J=G91 X[a1] F500", &look), Ok("$J=G91 X2 F500".into()));
        assert_eq!(fill("G0 X[1/3]", &look), Ok("G0 X0.3333".into()));
        assert_eq!(fill("G0 X[-0.00001]", &look), Ok("G0 X0".into()));
        assert_eq!(fill("G0 X[nix]", &look), Err(CalcErr::Unknown("nix".into())));
        assert_eq!(fill("G0 X[1", &look), Err(CalcErr::Syntax));
        assert_eq!(fill("G0 X1]", &look), Err(CalcErr::Syntax));
        assert_eq!(fill("G0 X[10^9]", &look), Err(CalcErr::Math));
        assert_eq!(fill(&format!("G0 X[1]{}", " Y1".repeat(40)), &look), Err(CalcErr::Long));
    }

    #[test]
    fn remembering() {
        assert_eq!(step("%X0 = posx, y0=max[1,2]"), Ok(Step::Set(vec![("x0".into(), "posx".into()), ("y0".into(), "max[1,2]".into())])));
        assert_eq!(step("% wait"), Ok(Step::Wait));
        for l in ["%posx=1", "%abs=1", "%wait=1", "%1a=2", "%a", "%a=", "%a b=1"] {
            assert_eq!(step(l), Err(CalcErr::Syntax), "{l}");
        }
    }

    #[test]
    fn position_needs_standstill() {
        assert!(reads_position("%x0=posx"));
        assert!(reads_position("G0 X[mposy+1]"));
        assert!(!reads_position("G0 X[x0]"));
        assert!(!reads_position("%x0=1"));
        assert_eq!(position("mposa"), Some((true, 3)));
        assert_eq!(position("posu"), None);
    }

    #[test]
    fn editor_check_knows_no_values() {
        assert_eq!(check("G0 X[irgendwas + 1]"), Ok(()));
        assert_eq!(check("G0 X[1/0]"), Ok(()));
        assert_eq!(check("G0 X[posx + ]"), Err(CalcErr::Syntax));
    }

    #[test]
    fn harmless_lines() {
        for l in ["G54", "G21 G90", "g21g90", "M5", "M9", "$G", "%x0=posx", "%wait"] {
            assert!(harmless(l), "{l}");
        }
        // moves, switches something on, changes settings or zero, or is unknown: not harmless
        for l in ["G0 X1", "G54 X1", "G1", "X10", "M3", "M3 S100", "M8", "M64 P0", "G28", "G30", "G92 X0", "G10 L20 P1 X0", "$H", "$J=G91 X1 F100", "$X", "$32=1", "T1", "M6",
            "G43.1 Z1", "G38.2 Z-10 F50", "[ESP444]RESTART", "S1000", "M0", "G90 G0", "G55.1", "", "M05.1", "G4 P1", "M110"] {
            assert!(!harmless(l), "{l}");
        }
    }
}
