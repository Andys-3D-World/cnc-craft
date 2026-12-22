//! KLEINER RECHNER – für die Zahlenfelder („100/3“, „dicke*2“) und die eigenen Generatoren (parttpl.rs).
//! Kein eval: eigener Parser, reine Rechnung. Winkel in Grad. Tiefe begrenzt, damit fremde Vorlagen nichts sprengen.
//!
//!   + - * / %  ^   Klammern   = <> < > <= >=   and or not   pi
//!   abs min max round floor ceil sqrt sin cos tan asin acos atan atan2 if(bedingung, dann, sonst)
//!
//! Komma: in den Klammern einer Funktion trennt es die Werte, sonst ist es das Dezimal-Komma.

const DEPTH_MAX: u32 = 40;
const ARGS_MAX: usize = 16;
pub const NAME_MAX: usize = 24;

#[derive(Debug, Clone, PartialEq)]
pub enum Err {
    Syntax,
    /// diesen Namen gibt es nicht
    Unknown(String),
    /// geteilt durch 0, Wurzel aus einer negativen Zahl …
    Math,
}

const FUNCS: [&str; 15] = ["abs", "min", "max", "round", "floor", "ceil", "sqrt", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "if"];
const WORDS: [&str; 4] = ["and", "or", "not", "pi"];

/// Darf ein Wert so heißen? Buchstaben (auch Umlaute), Ziffern, _; beginnt mit einem Buchstaben; alles klein geschrieben
pub fn name_ok(n: &str) -> bool {
    let mut c = n.chars();
    matches!(c.next(), Some(f) if f.is_alphabetic() || f == '_')
        && n.chars().count() <= NAME_MAX
        && c.all(|x| x.is_alphanumeric() || x == '_')
        && n == n.to_lowercase()
        && !FUNCS.contains(&n)
        && !WORDS.contains(&n)
}

/// Ausrechnen. `look` kennt die Namen (klein geschrieben).
pub fn eval(e: &str, look: &dyn Fn(&str) -> Option<f64>) -> Result<f64, Err> {
    let s: Vec<char> = e.to_lowercase().chars().collect();
    if s.len() > 400 {
        return Err(Err::Syntax);
    }
    let mut p = Parser { s: &s, i: 0, look, depth: 0, args: false };
    let v = p.or()?;
    p.skip();
    if p.i != s.len() {
        return Err(Err::Syntax);
    }
    if v.is_finite() {
        Ok(v)
    } else {
        Err(Err::Math)
    }
}

/// Getipptes in einem Zahlenfeld: (neuer Name, Wert). „dicke=3“ merkt den Namen, „100/3“ rechnet nur.
pub fn field(text: &str, look: &dyn Fn(&str) -> Option<f64>) -> Result<(Option<String>, f64), Err> {
    let t = text.trim().to_lowercase();
    let t = t.strip_prefix('=').unwrap_or(&t);
    if let Some((n, e)) = t.split_once('=') {
        let n = n.trim();
        if !name_ok(n) {
            return Err(Err::Syntax);
        }
        return Ok((Some(n.to_string()), eval(e, look)?));
    }
    Ok((None, eval(t, look)?))
}

/// Wert fürs Zahlenfeld: höchstens 4 Stellen, kein 1e-7, kein -0
pub fn field_text(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

struct Parser<'a> {
    s: &'a [char],
    i: usize,
    look: &'a dyn Fn(&str) -> Option<f64>,
    depth: u32,
    /// gerade in den Klammern einer Funktion mit mehreren Werten: Komma trennt
    args: bool,
}

impl Parser<'_> {
    fn skip(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> char {
        self.skip();
        self.s.get(self.i).copied().unwrap_or('\0')
    }
    fn eat(&mut self, w: &str) -> bool {
        self.skip();
        let w: Vec<char> = w.chars().collect();
        if !self.s[self.i..].starts_with(&w) {
            return false;
        }
        // Wörter (and, or, not) nur als ganzes Wort
        if w[0].is_alphabetic() && self.s.get(self.i + w.len()).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
            return false;
        }
        self.i += w.len();
        true
    }
    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, Err>) -> Result<T, Err> {
        if self.depth >= DEPTH_MAX {
            return Err(Err::Syntax);
        }
        self.depth += 1;
        let r = f(self);
        self.depth -= 1;
        r
    }
    fn or(&mut self) -> Result<f64, Err> {
        self.deeper(|p| {
            let mut v = p.and()?;
            while p.eat("or") {
                let w = p.and()?;
                v = yes(v != 0.0 || w != 0.0);
            }
            Ok(v)
        })
    }
    fn and(&mut self) -> Result<f64, Err> {
        let mut v = self.compare()?;
        while self.eat("and") {
            let w = self.compare()?;
            v = yes(v != 0.0 && w != 0.0);
        }
        Ok(v)
    }
    fn compare(&mut self) -> Result<f64, Err> {
        if self.eat("not") {
            return self.deeper(|p| Ok(yes(p.compare()? == 0.0)));
        }
        let a = self.sum()?;
        for op in ["<=", ">=", "<>", "!=", "==", "<", ">", "="] {
            if self.eat(op) {
                let b = self.sum()?;
                let same = (a - b).abs() < 1e-9;
                return Ok(yes(match op {
                    "<=" => a < b || same,
                    ">=" => a > b || same,
                    "<>" | "!=" => !same,
                    "<" => a < b && !same,
                    ">" => a > b && !same,
                    _ => same,
                }));
            }
        }
        Ok(a)
    }
    fn sum(&mut self) -> Result<f64, Err> {
        let mut v = self.product()?;
        loop {
            if self.eat("+") {
                v += self.product()?;
            } else if self.eat("-") {
                v -= self.product()?;
            } else {
                return Ok(v);
            }
        }
    }
    fn product(&mut self) -> Result<f64, Err> {
        let mut v = self.sign()?;
        loop {
            if self.eat("*") {
                v *= self.sign()?;
            } else if self.eat("/") {
                v /= self.sign()?;
            } else if self.eat("%") {
                let d = self.sign()?;
                v = v.rem_euclid(d);
            } else {
                return Ok(v);
            }
        }
    }
    fn sign(&mut self) -> Result<f64, Err> {
        self.deeper(|p| {
            if p.eat("-") {
                Ok(-p.sign()?)
            } else if p.eat("+") {
                p.sign()
            } else {
                let b = p.atom()?;
                if p.eat("^") {
                    Ok(b.powf(p.sign()?))
                } else {
                    Ok(b)
                }
            }
        })
    }
    fn atom(&mut self) -> Result<f64, Err> {
        let c = self.peek();
        if c == '(' {
            self.i += 1;
            let outer = std::mem::replace(&mut self.args, false);
            let v = self.or()?;
            self.args = outer;
            return if self.eat(")") { Ok(v) } else { Err(Err::Syntax) };
        }
        if c.is_ascii_digit() || c == '.' || c == ',' {
            return self.number();
        }
        if !(c.is_alphabetic() || c == '_') {
            return Err(Err::Syntax);
        }
        let from = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
            self.i += 1;
        }
        let name: String = self.s[from..self.i].iter().collect();
        if FUNCS.contains(&name.as_str()) {
            return self.func(&name);
        }
        match name.as_str() {
            "pi" => Ok(std::f64::consts::PI),
            "and" | "or" | "not" => Err(Err::Syntax),
            _ => (self.look)(&name).ok_or(Err::Unknown(name)),
        }
    }
    fn number(&mut self) -> Result<f64, Err> {
        let mut t = String::new();
        while let Some(&c) = self.s.get(self.i) {
            let comma = c == ',' && !self.args;
            if c.is_ascii_digit() {
                t.push(c);
            } else if (c == '.' || comma) && !t.contains('.') {
                t.push('.');
            } else {
                break;
            }
            self.i += 1;
        }
        let v: f64 = t.parse().map_err(|_| Err::Syntax)?;
        // Einheit direkt dahinter: 5mm, 2cm, 0.5in
        for (u, k) in [("mm", 1.0), ("cm", 10.0), ("in", 25.4)] {
            let end = self.i + u.len();
            let is = self.s.get(self.i..end).is_some_and(|w| w.iter().collect::<String>() == u);
            if is && !self.s.get(end).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
                self.i = end;
                return Ok(v * k);
            }
        }
        Ok(v)
    }
    fn func(&mut self, name: &str) -> Result<f64, Err> {
        if !self.eat("(") {
            return Err(Err::Syntax);
        }
        let outer = std::mem::replace(&mut self.args, true);
        let mut a = vec![self.or()?];
        while self.eat(",") || self.eat(";") {
            if a.len() >= ARGS_MAX {
                return Err(Err::Syntax);
            }
            a.push(self.or()?);
        }
        self.args = outer;
        if !self.eat(")") {
            return Err(Err::Syntax);
        }
        let need = match name {
            "min" | "max" => a.len(),
            "atan2" => 2,
            "if" => 3,
            "round" if a.len() == 2 => 2,
            _ => 1,
        };
        if a.len() != need {
            return Err(Err::Syntax);
        }
        let x = a[0];
        let v = match name {
            "abs" => x.abs(),
            "min" => a.iter().copied().fold(f64::INFINITY, f64::min),
            "max" => a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            "round" => {
                let k = 10f64.powi(a.get(1).copied().unwrap_or(0.0).clamp(0.0, 9.0) as i32);
                (x * k).round() / k
            }
            "floor" => x.floor(),
            "ceil" => x.ceil(),
            "sqrt" => x.sqrt(),
            "sin" => x.to_radians().sin(),
            "cos" => x.to_radians().cos(),
            "tan" => x.to_radians().tan(),
            "asin" => x.asin().to_degrees(),
            "acos" => x.acos().to_degrees(),
            "atan" => x.atan().to_degrees(),
            "atan2" => x.atan2(a[1]).to_degrees(),
            _ => a[if x != 0.0 { 1 } else { 2 }],
        };
        if v.is_nan() {
            return Err(Err::Math);
        }
        Ok(v)
    }
}

fn yes(b: bool) -> f64 {
    if b {
        1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(n: &str) -> Option<f64> {
        match n {
            "dicke" => Some(3.0),
            "höhe" => Some(20.0),
            _ => None,
        }
    }
    fn c(e: &str) -> f64 {
        eval(e, &look).unwrap_or_else(|x| panic!("{e}: {x:?}"))
    }

    #[test]
    fn calculates() {
        for (e, want) in [
            ("2+3*4", 14.0),
            ("(2+3)*4", 20.0),
            ("100/8", 12.5),
            ("12,5*2", 25.0),
            (".5+,5", 1.0),
            ("-2^2", -4.0),
            ("2^-1", 0.5),
            ("7%3", 1.0),
            ("dicke*2", 6.0),
            ("Höhe - DICKE", 17.0),
            ("max(3, 4, 2)", 4.0),
            ("min(3;1,5)", 1.0),
            ("max((1,5), 1)", 1.5),
            ("sin(30)", 0.5),
            ("atan2(1, 1)", 45.0),
            ("round(2.345, 2)", 2.35),
            ("if(dicke > 2, 10, 20)", 10.0),
            ("3 >= 3 and not 1 = 2", 1.0),
            ("1 > 2 or 2 <> 2", 0.0),
            ("2cm + 5mm", 25.0),
            ("1in/2", 12.7),
        ] {
            assert!((c(e) - want).abs() < 1e-9, "{e} = {}", c(e));
        }
    }

    #[test]
    fn says_what_is_wrong() {
        assert_eq!(eval("breite+1", &look), Err(Err::Unknown("breite".into())));
        assert_eq!(eval("1/0", &look), Err(Err::Math));
        assert_eq!(eval("sqrt(-1)", &look), Err(Err::Math));
        for e in ["", "2+", "(2", "2)", "1 2", "sin 3", "sin()", "atan2(1)", "1..2", "@"] {
            assert_eq!(eval(e, &look), Err(Err::Syntax), "{e}");
        }
        // fremde Vorlage mit tausend Klammern: Fehler statt Absturz
        assert_eq!(eval(&"(".repeat(300), &look), Err(Err::Syntax));
        assert_eq!(eval(&"-".repeat(300), &look), Err(Err::Syntax));
        assert_eq!(eval(&"9".repeat(500), &look), Err(Err::Syntax));
    }

    #[test]
    fn fields_remember_names() {
        assert_eq!(field("100/8", &look), Ok((None, 12.5)));
        assert_eq!(field("=dicke*2", &look), Ok((None, 6.0)));
        assert_eq!(field("Rand = dicke+1", &look), Ok((Some("rand".into()), 4.0)));
        for bad in ["sin=3", "pi=3", "2x=1", "a b=1"] {
            assert!(field(bad, &look).is_err(), "{bad}");
        }
        assert_eq!(field_text(100.0 / 3.0), "33.3333");
        assert_eq!(field_text(-0.000001), "0");
        assert_eq!(field_text(250.0), "250");
    }
}
