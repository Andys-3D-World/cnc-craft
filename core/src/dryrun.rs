//! PROBELAUF: das ganze Programm abfahren, Spindel, Laser und Brenner bleiben aus.
//!
//! Aus dem fertigen Programm wird nur übernommen, was hier ausdrücklich steht: Fahrten in X, Y und den Drehachsen, Bögen,
//! Vorschub, mm/Zoll, absolut/relativ. Alles andere fällt weg – Einschalten, Drehzahl, Leistung, Ausgänge, Kühlung,
//! Werkzeugwechsel, Pausen, Wartezeiten, Antasten – und Z: Zu Beginn hebt der Kopf auf die höchste Stelle des Programms
//! und bleibt dort. Nach unten fährt er nie. Kommt etwas vor, das ohne Z oder Werkzeug woanders hinführen würde, gibt es
//! keinen Probelauf.

/// Warum es keinen Probelauf gibt
#[derive(Debug, Clone, PartialEq)]
pub enum No {
    /// Zeile (0-basiert) mit etwas, das hier nicht geht
    Line(usize),
    /// anderes Koordinatensystem als das eingestellte (Zeile)
    Wcs(usize),
    /// relative Fahrten zusammen mit Fahrten, die wegfallen
    Relative,
    /// Lage der Z-Achse unbekannt
    Position,
    /// keine Fahrt in X oder Y
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dry {
    pub lines: Vec<String>,
    /// höchste Stelle des Programms (mm); None = das Programm bewegt Z nicht
    pub top: Option<f64>,
}

const TINY: f64 = 1e-3;

/// Wörter einer Zeile: Buchstabe, Zahl, Text der Zahl. None = etwas anderes als Wörter
fn words(line: &str) -> Option<Vec<(char, f64, String)>> {
    let mut out: Vec<(char, f64, String)> = vec![];
    let mut inside = false;
    let mut cur: Option<(char, String)> = None;
    let close = |cur: &mut Option<(char, String)>, out: &mut Vec<(char, f64, String)>| match cur.take() {
        Some((c, t)) => t.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| out.push((c, v, t))).is_some(),
        None => true,
    };
    for c in line.chars() {
        match c {
            ')' if inside => inside = false,
            _ if inside => {}
            '(' => inside = true,
            ';' => break,
            '%' | '/' => {}
            c if c.is_whitespace() => {}
            c if c.is_ascii_alphabetic() => {
                if !close(&mut cur, &mut out) {
                    return None;
                }
                cur = Some((c.to_ascii_uppercase(), String::new()));
            }
            '0'..='9' | '.' | '-' | '+' => cur.as_mut()?.1.push(c),
            _ => return None,
        }
    }
    close(&mut cur, &mut out).then_some(out)
}

fn num(v: f64) -> String {
    let t = format!("{v:.3}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" { "0".into() } else { t.into() }
}

/// `lines` = das Programm, wie es gesendet würde; `z_now` = Lage der Z-Achse jetzt (Werkstück, mm); `wcs` = eingestelltes
/// Koordinatensystem („G54“)
pub fn dry_run(lines: &[String], z_now: Option<f64>, wcs: &str) -> Result<Dry, No> {
    let mut out: Vec<String> = vec![];
    let mut top: Option<f64> = None;
    let (mut motion, mut xy_plane, mut rel, mut scale) = (Some(0u8), true, false, 1.0);
    let (mut went_rel, mut left_out, mut moves) = (false, false, false);
    let mut feed: Option<String> = None;
    // zum Zusammenfassen gerader Stücke (Bilder bestehen aus Tausenden): Lage und Text je Achse, letztes gerades Stück
    let mut at: [Option<(f64, String)>; 2] = [None, None];
    let mut last: Option<([f64; 2], [f64; 2], Option<String>)> = None;
    'lines: for (i, l) in lines.iter().enumerate() {
        let ws = words(l).ok_or(No::Line(i))?;
        let has = |c: &str| ws.iter().any(|w| c.contains(w.0));
        let (mut skip, mut moved) = (false, false);
        let mut modal: Vec<String> = vec![];
        for (c, v, t) in &ws {
            match c {
                'G' => match (v * 10.0).round() as i64 {
                    g @ (0 | 10 | 20 | 30) => motion = Some((g / 10) as u8),
                    40 | 400 | 490 | 610 | 611 | 640 | 970 => skip |= *v == 4.0,
                    170 => xy_plane = true,
                    180 | 190 => xy_plane = false,
                    200 | 210 => {
                        scale = if *v == 20.0 { 25.4 } else { 1.0 };
                        modal.push(format!("G{t}"));
                    }
                    900 | 910 => {
                        rel = *v == 91.0;
                        modal.push(format!("G{t}"));
                    }
                    911 | 930 | 940 => modal.push(format!("G{t}")),
                    540..=599 if (v.fract() == 0.0 || *v > 59.0) => {
                        if format!("G{}", num(*v)) != wcs {
                            return Err(No::Wcs(i));
                        }
                    }
                    // Referenzfahrten, Maschinenkoordinaten, Antasten: Diese Fahrten fallen weg
                    280 | 300 | 530 | 382..=385 => {
                        left_out |= has("XYABC");
                        skip = true;
                    }
                    281 | 301 | 430 | 431 | 432 | 921 | 922 | 923 => skip = true,
                    // nur die Höhe neu benannt: egal, Z fährt nicht
                    920 | 100 if !has("XYABC") => skip = true,
                    800 => motion = None,
                    _ => return Err(No::Line(i)),
                },
                // Unterprogramme: ohne sie fehlte ein Teil der Bahn
                'M' if (96.0..100.0).contains(v) => return Err(No::Line(i)),
                'M' if *v == 2.0 || *v == 30.0 => break 'lines,
                'F' => feed = Some(t.clone()),
                'O' | 'U' | 'V' | 'W' => return Err(No::Line(i)),
                _ => {}
            }
        }
        if !modal.is_empty() {
            out.push(modal.join(" "));
            last = None;
        }
        if skip {
            // danach weiß hier niemand, wo der Kopf steht: das nächste Stück wird nicht zusammengefasst
            continue;
        }
        if !rel {
            for w in ws.iter().filter(|w| w.0 == 'Z') {
                top = Some(top.map_or(w.1 * scale, |t: f64| t.max(w.1 * scale)));
            }
        }
        let Some(m) = motion else {
            if has("XYZABC") {
                return Err(No::Line(i));
            }
            continue;
        };
        let arc = m >= 2 && xy_plane;
        let keep: &str = if arc { "XYABCIJR" } else { "XYABC" };
        if has("XYABC") || (arc && has("IJ")) {
            moved = true;
        }
        if !moved {
            continue;
        }
        moves = true;
        went_rel |= rel;
        // Bogen in einer anderen Ebene: Von oben gesehen ist er eine Gerade
        let g = if m >= 2 && !arc { 1 } else { m };
        let f = (g > 0).then(|| feed.take()).flatten();
        let from = [at[0].as_ref().map(|a| a.0), at[1].as_ref().map(|a| a.0)];
        for (k, c) in ['X', 'Y'].into_iter().enumerate() {
            if let Some(w) = ws.iter().find(|w| w.0 == c) {
                at[k] = (!rel).then(|| (w.1, w.2.clone()));
            }
        }
        let to = [at[0].as_ref().map(|a| a.0), at[1].as_ref().map(|a| a.0)];
        let plain = g == 1 && !rel && !has("ABC");
        if let ([Some(ax), Some(ay)], [Some(bx), Some(by)], true) = (from, to, plain) {
            if let Some((s, e, f0)) = last.take().filter(|p| f.is_none() && p.1 == [ax, ay]) {
                let (u, v) = ([e[0] - s[0], e[1] - s[1]], [bx - ax, by - ay]);
                let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
                if lv == 0.0 || (lu > 0.0 && (u[0] * v[1] - u[1] * v[0]).abs() <= 1e-9 * lu * lv && u[0] * v[0] + u[1] * v[1] > 0.0) {
                    let t = |k: usize| at[k].as_ref().map_or(String::new(), |a| a.1.clone());
                    let line = format!("G1 X{} Y{}{}", t(0), t(1), f0.as_ref().map_or(String::new(), |f| format!(" F{f}")));
                    if let Some(l) = out.last_mut() {
                        *l = line;
                    }
                    last = Some((s, [bx, by], f0));
                    continue;
                }
            }
            last = Some(([ax, ay], [bx, by], f.clone()));
        } else {
            last = None;
        }
        let mut line = format!("G{g}");
        for (c, _, t) in ws.iter().filter(|w| keep.contains(w.0)) {
            line.push_str(&format!(" {c}{t}"));
        }
        if let Some(f) = f {
            line.push_str(&format!(" F{f}"));
        }
        out.push(line);
    }
    if !moves {
        return Err(No::Empty);
    }
    if went_rel && left_out {
        return Err(No::Relative);
    }
    let mut head = vec!["M5 S0".to_string(), "M9".into(), "G17 G21 G90 G94".into()];
    if let Some(t) = top {
        let z = z_now.filter(|z| z.is_finite()).ok_or(No::Position)?;
        if z < t - TINY {
            head.push(format!("G0 Z{}", num(t)));
        }
    }
    head.extend(out);
    Ok(Dry { lines: head, top })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(g: &str, z: Option<f64>) -> Result<Dry, No> {
        dry_run(&g.lines().map(String::from).collect::<Vec<_>>(), z, "G54")
    }
    fn body(g: &str) -> Vec<String> {
        run(g, Some(100.0)).unwrap().lines[3..].to_vec()
    }

    #[test]
    fn plasma_keeps_only_the_way() {
        let g = "G21\nG90 G54\nG0 Z20\nM0 (Kabel)\nG0 X10 Y10\nG38.2 Z-50 F200\nG92 Z0\nG0 Z3.8\nM3 S1000\nG4 P0.5\nM62 P1\nG1 Z1.5 F900\nG1 X20 F2500\nG2 X30 Y20 I0 J10\nM5\nG92.1\nG0 Z20\nG53 G0 X0 Y0\nM30\nG0 X999";
        let d = run(g, Some(4.0)).unwrap();
        assert_eq!(d.lines, ["M5 S0", "M9", "G17 G21 G90 G94", "G0 Z20", "G21", "G90", "G0 X10 Y10", "G1 X20 F2500", "G2 X30 Y20 I0 J10"]);
        assert_eq!(d.top, Some(20.0));
        // schon höher: Z bleibt, nach unten geht es nie
        assert!(!run(g, Some(25.0)).unwrap().lines.iter().any(|l| l.contains('Z')));
        assert_eq!(run(g, None), Err(No::Position));
        // ohne Z im Programm fährt Z nicht, die Lage ist egal
        assert_eq!(run("G0 X1\nG1 X5 S300 F100", None).unwrap(), Dry { lines: vec!["M5 S0".into(), "M9".into(), "G17 G21 G90 G94".into(), "G0 X1".into(), "G1 X5 F100".into()], top: None });
    }

    #[test]
    fn feed_units_and_heights() {
        // Vorschub einer weggelassenen Z-Fahrt gilt weiter, wie im Programm
        assert_eq!(body("G0 X0 Y0 F50\nG1 Z-1 F300\nX10\nY10 F900"), ["G0 X0 Y0", "G1 X10 F300", "G1 Y10 F900"]);
        // Zoll: Höhe in mm, danach wieder Zoll
        assert_eq!(run("G20\nG0 Z1\nG0 X2\nG1 X3 F10", Some(0.0)).unwrap().lines[3..], ["G0 Z25.4", "G20", "G0 X2", "G1 X3 F10"]);
        // Werkzeuglänge ist keine Höhe
        assert_eq!(run("G43.1 Z80\nG0 Z5\nG0 X1", Some(0.0)).unwrap().top, Some(5.0));
    }

    #[test]
    fn arcs() {
        assert_eq!(body("G0 X5 Y0\nG3 I-5 J0 Z-1 F200\nG3 I-5 J0"), ["G0 X5 Y0", "G3 I-5 J0 F200", "G3 I-5 J0"]);
        // Bogen über X und Z: von oben eine Gerade
        assert_eq!(body("G0 X0 Y0\nG18\nG2 X10 Z0 I5 K0 F100\nG17\nG2 X20 I5"), ["G0 X0 Y0", "G1 X10 F100", "G2 X20 I5"]);
    }

    #[test]
    fn straight_pieces_become_one() {
        assert_eq!(body("G0 X0 Y0\nG1 X1 S10 F500\nX2 S20\nX3S0\nY5\nY4\nX4 F800\nX5"), ["G0 X0 Y0", "G1 X3 Y0 F500", "G1 Y5", "G1 Y4", "G1 X5 Y4 F800"]);
    }

    #[test]
    fn relative_and_unknown_things() {
        assert_eq!(body("G0 X0\nG91\nG1 X1 Z-1 F100\nX1\nG90"), ["G0 X0", "G91", "G1 X1 F100", "G1 X1", "G90"]);
        assert_eq!(body("G91 G28 Z0\nG90\nG0 X1"), ["G91", "G90", "G0 X1"]);
        assert_eq!(run("G53 G0 X0\nG91\nG0 X1", Some(0.0)), Err(No::Relative));
        for bad in ["G92 X0", "G10 L20 P1 X0", "G41 D1", "G81 X1 Z-1 R1", "M98 P1", "#1=2", "G95", "G33 Z-5 K1", "G68 R5", "$H", "O100", "G52 X1", "G96 S100"] {
            assert_eq!(run(&format!("G0 X1\n{bad}\nG0 X2"), Some(0.0)), Err(No::Line(1)), "{bad}");
        }
        assert_eq!(run("G0 X1\nG55\nG0 X2", Some(0.0)), Err(No::Wcs(1)));
        assert_eq!(run("G0 Z5\nM3\nG1 Z-1 F10", Some(0.0)), Err(No::Empty));
        assert_eq!(body("G10 L20 P1 Z0\nG0 X1"), ["G0 X1"]);
    }
}
