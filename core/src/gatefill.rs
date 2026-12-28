//! ZAUN- UND TORFÜLLUNG: ein Rahmen mit Stäben, Wellen, Schuppen, Ringen, Strahlen oder Schilf, alles aus einem Stück Blech.
//! Muster selbst gerechnet. Der obere Rand ist gerade, ein Bogen nach oben oder eine Mulde.
use crate::flatkit::{area_of, circle, closed, cut, material, ribbon, XY};
use crate::polyclip::Multi;
use crate::polyoffset::{offset_polygon, polygon_area};
use std::f64::consts::PI;

pub const PATTERNS: [&str; 12] = ["bars", "lean", "diamond", "waves", "scales", "rings", "rays", "reed", "arches", "comb", "leaves", "tree"];
pub const TOPS: [&str; 6] = ["flat", "arch", "dip", "bell", "gable", "slope"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub pattern: String,
    pub top: String,
    pub w: f64,
    /// Höhe an den Seiten; `rise` = Bogen, Schwung oder Giebel darüber, Mulde darunter; bei der Schräge ist es rechts so viel höher
    pub h: f64,
    pub rise: f64,
    pub rim: f64,
    /// Breite der Stäbe und Lücke dazwischen
    pub bar: f64,
    pub gap: f64,
    /// Neigung der Stäbe aus der Senkrechten (Grad)
    pub angle: f64,
    /// Löcher in den Ecken (0 = keine)
    pub hole: f64,
}
#[derive(Default, Debug)]
pub struct Fill {
    pub area: Multi,
    pub loose: usize,
    pub openings: usize,
    /// wirkliche Lücke zwischen zwei Stäben (nur gerade und schräge Stäbe)
    pub gap: Option<f64>,
    /// Material neben den Eck-Löchern
    pub wall: Option<f64>,
}

fn outer(o: &Opts) -> Vec<XY> {
    let rise = match o.top.as_str() {
        "arch" | "bell" | "gable" | "slope" => o.rise,
        "dip" => -o.rise.min(o.h * 0.6),
        _ => 0.0,
    };
    let mut p = vec![[0.0, 0.0], [o.w, 0.0]];
    if rise == 0.0 {
        p.extend([[o.w, o.h], [0.0, o.h]]);
        return p;
    }
    match o.top.as_str() {
        // Schwung: an den Seiten waagerecht, zur Mitte hinauf
        "bell" => {
            p.extend((0..=96).map(|i| i as f64 / 96.0).map(|t| [o.w * (1.0 - t), o.h + o.rise * (1.0 - (2.0 * PI * t).cos()) / 2.0]));
            return p;
        }
        "gable" => {
            p.extend([[o.w, o.h], [o.w / 2.0, o.h + o.rise], [0.0, o.h]]);
            return p;
        }
        "slope" => {
            p.extend([[o.w, o.h + o.rise], [0.0, o.h]]);
            return p;
        }
        _ => {}
    }
    // Kreisbogen über die ganze Breite
    let a = rise.abs().min(o.w / 2.0);
    let r = (o.w * o.w / 4.0 + a * a) / (2.0 * a);
    let half = ((o.w / 2.0) / r).clamp(-1.0, 1.0).asin();
    let half = if a > r { PI - half } else { half };
    let n = 96;
    p.extend((0..=n).map(|i| half - 2.0 * half * i as f64 / n as f64).map(|t| [o.w / 2.0 + r * t.sin(), o.h + rise.signum() * (r * t.cos() - (r - a))]));
    p
}

/// Fester Zufall: gleiche Eingaben, gleiches Schilf
fn chance(i: usize, k: usize) -> f64 {
    let v = ((i as f64 * 12.9898 + k as f64 * 78.233).sin() * 43758.5453).abs();
    v - v.floor()
}
fn arc(c: XY, r: f64, a0: f64, a1: f64) -> Vec<XY> {
    let n = ((crate::flatkit::steps(r) as f64 * (a1 - a0).abs() / (2.0 * PI)).ceil() as usize).max(4);
    (0..=n).map(|i| a0 + (a1 - a0) * i as f64 / n as f64).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
}
/// Halm: unten breit, oben schmal und rund, zur Seite gebogen; mit Kolben wird er zum Rohrkolben
fn blade(x: f64, h: f64, lean: f64, wide: f64, tip: f64, head: bool) -> Vec<Multi> {
    let n = 40;
    let mid = |t: f64| [x + lean * t * t, h * t];
    let half = |t: f64| if head { (wide * 0.3).max(tip / 2.0) } else { (wide / 2.0 * (1.0 - t).powf(0.7)).max(tip / 2.0) };
    let side = |s: f64| (0..=n).map(move |i| i as f64 / n as f64).map(move |t| [mid(t)[0] + s * half(t), mid(t)[1]]);
    let mut out = vec![area_of(side(1.0).chain(side(-1.0).collect::<Vec<_>>().into_iter().rev()).collect()), area_of(circle(mid(1.0), half(1.0) * 1.002))];
    if head {
        let l: Vec<XY> = (0..=12).map(|i| mid(0.72 + 0.16 * i as f64 / 12.0)).collect();
        out.push(ribbon(&l, wide * 1.5));
        out.extend([l[0], l[12]].map(|q| area_of(circle(q, wide * 0.7502))));
    }
    out
}

/// Blatt: zwei Bögen, die sich an beiden Enden treffen
fn leaf(from: XY, to: XY, wide: f64) -> Multi {
    let d = [to[0] - from[0], to[1] - from[1]];
    let side = |s: f64| (0..=20).map(move |i| i as f64 / 20.0).map(move |t| {
        let k = s * wide / 2.0 * (PI * t).sin() / d[0].hypot(d[1]);
        [from[0] + d[0] * t - d[1] * k, from[1] + d[1] * t + d[0] * k]
    });
    area_of(side(-1.0).chain(side(1.0).skip(1).take(19).collect::<Vec<_>>().into_iter().rev()).collect())
}
/// weicher Bogen von `a` in Richtung `d` nach `b`
fn sweep(a: XY, d: XY, b: XY) -> Vec<XY> {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]) * 0.45;
    let m = [a[0] + d[0] * l, a[1] + d[1] * l];
    (0..=14).map(|i| i as f64 / 14.0).map(|t| [0, 1].map(|k| (1.0 - t) * (1.0 - t) * a[k] + 2.0 * t * (1.0 - t) * m[k] + t * t * b[k])).collect()
}
/// Ast: ein Streifen, der von `w0` auf `w1` schmaler wird
fn limb(path: &[XY], w0: f64, w1: f64) -> Multi {
    let n = path.len() - 1;
    let side = |s: f64| (0..=n).map(move |i| {
        let (a, b) = (path[i.max(1) - 1], path[(i + 1).min(n)]);
        let d = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        let k = s * (w0 + (w1 - w0) * i as f64 / n as f64) / 2.0 / d;
        [path[i][0] + (b[1] - a[1]) * k, path[i][1] - (b[0] - a[0]) * k]
    });
    area_of(side(1.0).chain(side(-1.0).collect::<Vec<_>>().into_iter().rev()).collect())
}
/// Äste zu den Punkten `to` am Rahmen: Der Baum teilt sich, bis jeder Ast einen Punkt hat. So wächst jeder Ast am Rahmen an
fn branches(at: XY, dir: XY, to: &[XY], o: &Opts, inner: &[XY], list: &mut Vec<Multi>) {
    let wide = |n: usize| (o.bar * (n as f64).powf(0.42)).min(o.bar * 3.2);
    let far = |q: XY| (q[0] - at[0]).hypot(q[1] - at[1]);
    if to.len() == 1 {
        let path = sweep(at, dir, to[0]);
        // Blätter nur, wo Platz ist
        let (m, n) = (path[7], path[8]);
        let l = (o.gap * 0.75).min(far(to[0]) * 0.4);
        let a = (n[1] - m[1]).atan2(n[0] - m[0]);
        if l > 1.8 * o.bar {
            let tip = |s: f64| [m[0] + l * (a + s).cos(), m[1] + l * (a + s).sin()];
            list.extend([0.9, -0.9].map(tip).into_iter().filter(|q| crate::motifs::gap(inner, *q) > 1.5 * o.bar).map(|q| leaf(m, q, l * 0.45)));
        }
        list.push(ribbon(&path, o.bar));
        return;
    }
    for part in to.chunks(to.len().div_ceil(2)) {
        let c = [0, 1].map(|k| part.iter().map(|q| q[k]).sum::<f64>() / part.len() as f64);
        let next = if part.len() == 1 { part[0] } else { [0, 1].map(|k| at[k] + (c[k] - at[k]) * 0.42) };
        if part.len() == 1 {
            branches(at, dir, part, o, inner, list);
            continue;
        }
        let path = sweep(at, dir, next);
        let e = [path[14][0] - path[13][0], path[14][1] - path[13][1]];
        let k = e[0].hypot(e[1]).max(1e-9);
        // am Ende so breit wie der nächste Ast am Anfang: keine Absätze
        let end = wide(part.len().div_ceil(2));
        list.push(limb(&path, wide(part.len()), end));
        list.push(area_of(circle(next, end / 2.0 * 1.002)));
        branches(next, [e[0] / k, e[1] / k], part, o, inner, list);
    }
}

/// Feld ohne die Stäbe. Treffen sich zu viele Kanten fast genau, bricht die Flächen-Rechnung ab: dann rückt jeder Stab für
/// sich um Tausendstel mm
fn field(inner: &[XY], list: &[Multi]) -> Result<Multi, String> {
    let mut last = Err(String::new());
    for k in 0..12 {
        let near = |v: f64| (v * 1e4).round() / 1e4;
        let l: Vec<Multi> = list
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let d = [0, 1].map(|a| (chance(i, 10 + 2 * k + a) - 0.5) * 2e-3 * k as f64);
                m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [near(q[0] + d[0]), near(q[1] + d[1])]).collect()).collect()).collect()
            })
            .collect();
        last = cut(area_of(inner.iter().map(|q| q.map(near)).collect()), &l);
        if last.is_ok() {
            break;
        }
    }
    last
}

pub fn fill(o: &Opts) -> Result<Fill, String> {
    let out = outer(o);
    let inside = |d: f64| offset_polygon(&out, -d, 0.01).into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs()));
    let Some(inner) = inside(o.rim) else { return Ok(Fill::default()) };
    let high = out.iter().map(|q| q[1]).fold(0.0, f64::max);
    let (free, pitch) = (o.w - 2.0 * o.rim, o.bar + o.gap);
    let mut list: Vec<Multi> = vec![];
    let mut gap = None;
    match o.pattern.as_str() {
        "bars" => {
            let n = ((free - o.gap) / pitch).round().max(0.0);
            let g = (free - n * o.bar) / (n + 1.0);
            gap = Some(g);
            list.extend((0..n as usize).map(|i| o.rim + g + o.bar / 2.0 + i as f64 * (g + o.bar)).map(|x| ribbon(&[[x, 0.0], [x, high]], o.bar)));
        }
        "lean" | "diamond" => {
            let t = o.angle.clamp(-75.0, 75.0).to_radians();
            let step = pitch / t.cos();
            let slope = t.tan() * high;
            let n = ((o.w + slope.abs()) / step).ceil() as i64 + 1;
            gap = Some(o.gap);
            for i in -n..=n {
                let x = o.w / 2.0 + i as f64 * step;
                list.push(ribbon(&[[x - slope / 2.0, 0.0], [x + slope / 2.0, high]], o.bar));
                if o.pattern == "diamond" && slope != 0.0 {
                    list.push(ribbon(&[[x + slope / 2.0, 0.0], [x - slope / 2.0, high]], o.bar));
                }
            }
        }
        "waves" => {
            // zwei Nachbarn schwingen gegeneinander und berühren sich: dazwischen bleiben Blätter
            let n = (free / pitch).round().max(1.0);
            let p = free / n;
            let a = (p - o.bar * 0.55) / 2.0;
            // ganze halbe Wellen zwischen oben und unten
            let clear = (high - 2.0 * o.rim).max(1.0);
            let len = 2.0 * clear / (clear / (p * 1.6)).round().max(1.0);
            let m = (high / 4.0).ceil().clamp(24.0, 400.0) as usize;
            for i in 0..=n as usize {
                let (x, s) = (o.rim + i as f64 * p, if i % 2 == 0 { 1.0 } else { -1.0 });
                list.push(ribbon(&(0..=m).map(|k| high * k as f64 / m as f64).map(|y| [x + s * a * (2.0 * PI * (y - o.rim) / len).sin(), y]).collect::<Vec<_>>(), o.bar));
            }
        }
        "scales" => {
            let n = (free / (2.0 * pitch)).round().max(1.0);
            let r = free / n / 2.0;
            for j in 0..=(high / r).ceil() as i64 {
                for i in -1..=n as i64 {
                    let x = o.rim + r + 2.0 * r * i as f64 + if j % 2 == 0 { 0.0 } else { r };
                    // knapp über den Halbkreis hinaus, damit die Enden im Bogen darunter stecken
                    list.push(ribbon(&arc([x, o.rim + r * j as f64], r, -0.03, PI + 0.03), o.bar));
                }
            }
        }
        "rings" => {
            let n = (free / (pitch + o.bar * 0.4)).round().max(1.0);
            let p = free / n;
            let r = (p + o.bar * 0.6) / 2.0;
            for j in 0..=(high / p).ceil() as i64 {
                for i in 0..n as i64 {
                    let c = [o.rim + p * (i as f64 + 0.5), o.rim + p * (j as f64 + 0.5)];
                    if r > o.bar {
                        list.push(cut(area_of(circle(c, r)), &[area_of(circle(c, r - o.bar))])?);
                    }
                }
            }
        }
        "rays" => {
            let c = [o.w / 2.0, 0.0];
            let r0 = (o.w * 0.14 + o.rim).max(pitch);
            let far = (o.w / 2.0).hypot(high);
            let n = (PI * (o.w / 2.0) / pitch).round().max(4.0);
            for i in 1..n as usize {
                let (s, k) = (PI * i as f64 / n).sin_cos();
                list.push(ribbon(&[[c[0] + k * (r0 - o.bar * 0.4), s * (r0 - o.bar * 0.4)], [c[0] + k * far, s * far]], o.bar));
            }
            list.push(ribbon(&arc(c, r0, 0.0, PI), o.bar * 1.3));
            let r1 = r0 + (o.w / 2.0 - r0) * 0.55;
            list.push(ribbon(&arc(c, r1, 0.0, PI), o.bar));
        }
        // gerade Stäbe, oben verschlungene Bögen über je zwei Lücken
        "arches" => {
            let n = ((free - o.gap) / pitch).round().max(1.0);
            let p = (free + o.bar) / (n + 1.0);
            let x = |i: f64| o.rim - o.bar / 2.0 + i * p;
            let low = out.iter().filter(|q| q[1] > 1.0).map(|q| q[1]).fold(f64::MAX, f64::min) - o.rim;
            let spring = (low - p - o.bar * 0.4).max(o.rim);
            gap = Some(p - o.bar);
            list.extend((1..=n as usize).map(|i| ribbon(&[[x(i as f64), 0.0], [x(i as f64), spring + 0.02]], o.bar)));
            for i in 0..=n as usize + 1 {
                list.push(ribbon(&arc([x(i as f64), spring], p, 0.0, PI), o.bar));
            }
            // eine Leiste auf den Bögen, darüber gehen die Stäbe weiter
            if high - o.rim > low + 1.0 {
                list.push(ribbon(&[[0.0, spring + p + o.bar * 0.4], [o.w, spring + p + o.bar * 0.4]], o.bar));
                list.extend((1..=n as usize).map(|i| ribbon(&[[x(i as f64), spring + p + o.bar * 0.4], [x(i as f64), high]], o.bar)));
            }
        }
        // Waben
        "comb" => {
            let n = (free / pitch).round().max(1.0);
            let p = free / n;
            let r = p / 3f64.sqrt();
            for j in -1..=(high / (1.5 * r)).ceil() as i64 {
                for i in -1..=n as i64 {
                    let c = [o.rim + p * (i as f64 + if j % 2 == 0 { 0.5 } else { 1.0 }), o.rim + r * 1.5 * j as f64 + r * 0.2];
                    let q = |k: usize| { let a = PI / 6.0 + PI / 3.0 * k as f64; [c[0] + r * a.cos(), c[1] + r * a.sin()] };
                    // drei Kanten je Wabe, die anderen gehören den Nachbarn; die Ecke füllt ein Kreis
                    list.extend((0..3).map(|k| ribbon(&[q(k), q(k + 1)], o.bar)));
                    list.extend([0, 1].map(|k| area_of(circle(q(k), o.bar / 2.0 * 1.15))));
                }
            }
        }
        // Stängel mit Blättern, abwechselnd links und rechts
        "leaves" => {
            let n = (free / (1.5 * pitch)).round().max(1.0);
            let p = free / n;
            let l = (p - o.bar) * 0.72;
            let step = l * 0.95;
            for i in 0..n as usize {
                let x = o.rim + p * (i as f64 + 0.5);
                list.push(ribbon(&[[x, 0.0], [x, high]], o.bar));
                let m = ((high - 2.0 * o.rim) / step).floor() as usize;
                let roof = out.iter().zip(out.iter().cycle().skip(1)).filter(|(a, b)| (a[0] > x) != (b[0] > x)).map(|(a, b)| a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])).fold(0.0, f64::max);
                for k in 0..m {
                    let y = o.rim + step * (k as f64 + 0.35);
                    let s = if (k + i) % 2 == 0 { 1.0 } else { -1.0 };
                    if y + l * 1.1 < roof - o.rim * 1.1 {
                        list.push(leaf([x, y], [x + s * l * 0.62, y + l * 0.78], l * 0.42));
                    }
                }
            }
        }
        // Baum, dessen Äste am Rahmen anwachsen
        "tree" => {
            let mid = o.w / 2.0;
            let fork = [mid, o.rim + (o.h - 2.0 * o.rim).max(1.0) * 0.26];
            // Ziele gleichmäßig auf der Mitte des Rahmens, von rechts unten über oben nach links unten
            let track = offset_polygon(&out, -o.rim / 2.0, 0.01).into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())).unwrap_or_default();
            let low = o.rim + (o.h - 2.0 * o.rim).max(1.0) * 0.2;
            let mut line: Vec<XY> = track.iter().chain(track.first()).zip(track.iter().cycle().skip(1)).flat_map(|(a, b)| {
                let m = ((b[0] - a[0]).hypot(b[1] - a[1]) / 4.0).ceil().max(1.0) as usize;
                let (a, b) = (*a, *b);
                (0..m).map(move |i| i as f64 / m as f64).map(move |t| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
            }).filter(|q| q[1] > low).collect();
            // Winkel ab senkrecht nach unten: auch Punkte unter der Gabel bleiben in der Reihe
            let turn = |q: &XY| ((q[1] - fork[1]).atan2(q[0] - mid) + PI / 2.0).rem_euclid(2.0 * PI);
            line.sort_by(|a, b| turn(a).total_cmp(&turn(b)));
            line.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
            let run: Vec<f64> = line.windows(2).scan(0.0, |s, w| { *s += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]); Some(*s) }).collect();
            let all = run.last().copied().unwrap_or(0.0);
            // 8, 16, 32 … Enden: so sind beide Hälften gleich
            let n = [8usize, 16, 32, 64].into_iter().min_by(|a, b| (*a as f64 / all * 1.5 * pitch).ln().abs().total_cmp(&(*b as f64 / all * 1.5 * pitch).ln().abs())).unwrap_or(16);
            let to: Vec<XY> = (0..n).map(|i| all * (i as f64 + 0.5) / n as f64).filter_map(|s| run.iter().position(|r| *r >= s).map(|i| line[i + 1])).collect();
            if to.is_empty() {
                return Err("small".into());
            }
            let foot = (o.bar * 4.2).min(o.w * 0.2);
            // Stamm: unten breiter, oben so breit wie die beiden Äste
            let thick = (o.bar * (n.div_ceil(2) as f64).powf(0.42)).min(o.bar * 3.2) / 2.0;
            let side = |s: f64| (0..=16).map(move |i| i as f64 / 16.0).map(move |t| [mid + s * (thick + (foot - thick) * (1.0 - t).powi(3)), fork[1] * t]);
            list.push(area_of(side(1.0).chain(side(-1.0).collect::<Vec<_>>().into_iter().rev()).collect()));
            list.push(area_of(circle(fork, thick * 1.002)));
            branches(fork, [0.0, 1.0], &to, o, &inner, &mut list);
        }
        _ => {
            let n = (free / pitch).round().max(1.0) as usize;
            let up = high - o.rim;
            for i in 0..n {
                let x = o.rim + free * (i as f64 + 0.5 + 0.5 * (chance(i, 1) - 0.5)) / n as f64;
                let head = i % 4 == 2;
                let h = o.rim + up * if head { 0.72 + 0.2 * chance(i, 2) } else { 0.45 + 0.45 * chance(i, 2) };
                let lean = (chance(i, 3) - 0.5) * if head { 1.6 } else { 5.0 } * pitch;
                list.extend(blade(x, h, lean, o.bar * 1.7, o.bar * 0.6, head));
            }
        }
    }
    // Die Öffnungen sind das Feld im Rahmen ohne die Stäbe. Winzige, wo sich Stäbe fast treffen, bleiben zu; Material mitten
    // in einer Öffnung hinge an nichts
    let tiny = (o.bar * o.bar).min(o.gap * o.gap * 0.2);
    let free = field(&inner, &list)?;
    let loose = free.iter().map(|p| p.len() - 1).sum();
    let mut rings = vec![closed(out)];
    rings.extend(free.into_iter().filter_map(|p| p.into_iter().next()).filter(|r| polygon_area(r).abs() >= tiny));
    let openings = rings.len() - 1;
    // Löcher in den Ecken, mitten im Rahmen
    let mut wall = None;
    if o.hole > 0.0 {
        let d = o.rim / 2.0;
        // unter einem Bogen oder einer Mulde ist die Ecke oben schräg: tiefer setzen
        let top = o.h - if o.top == "dip" { d + o.rim } else { d };
        // Schräge: rechts oben sitzt das Loch genauso weit unter der Kante
        let far = if o.top == "slope" { o.h + o.rise * (1.0 - d / o.w) - d * (1.0f64).hypot(o.rise / o.w) } else { top };
        let spots = [[d, d], [o.w - d, d], [d, top], [o.w - d, far]];
        rings.extend(spots.map(|c| closed(circle(c, o.hole / 2.0))));
        wall = Some(d - o.hole / 2.0);
    }
    Ok(Fill { area: vec![rings], loose, openings, gap, wall })
}
/// Gewicht in kg bei `t` mm Dicke: Stahl, Aluminium
pub fn weight(m: &Multi, t: f64) -> [f64; 2] {
    [7.85e-6, 2.7e-6].map(|k| material(m) * t * k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};

    fn opts(p: &str) -> Opts {
        Opts { pattern: p.into(), top: "flat".into(), w: 900.0, h: 700.0, rise: 120.0, rim: 40.0, bar: 14.0, gap: 60.0, angle: 30.0, hole: 9.0 }
    }

    #[test]
    fn every_pattern_is_one_piece() {
        for p in PATTERNS {
            for top in TOPS {
                let o = Opts { top: top.into(), ..opts(p) };
                let f = fill(&o).unwrap();
                assert_eq!((f.loose, f.area.len()), (0, 1), "{p} {top}");
                let b = span(&f.area);
                assert!((b[2] - b[0] - 900.0).abs() < 1e-6 && (b[3] - if matches!(top, "flat" | "dip") { 700.0 } else { 820.0 }).abs() < 0.01, "{p} {top} {b:?}");
                assert!(f.openings >= 6, "{p} {top}: {}", f.openings);
                // vier Schraubenlöcher sind noch da
                assert_eq!(f.area[0].iter().filter(|r| (polygon_area(r).abs() - PI * 20.25).abs() < 1.0).count(), 4, "{p} {top}");
            }
        }
    }

    /// viele Maße durcheinander: es gibt immer ein Ergebnis aus einem Stück
    #[test]
    fn odd_sizes_work_too() {
        for (i, p) in PATTERNS.iter().cycle().take(144).enumerate() {
            let c = |k: usize, a: f64, b: f64| (a + (b - a) * chance(i, k)).round();
            let top = TOPS[(i / 12) % 6].into();
            let o = Opts { top, w: c(1, 300.0, 2000.0), h: c(2, 250.0, 1600.0), rise: c(3, 20.0, 300.0), rim: c(4, 15.0, 60.0), bar: c(5, 6.0, 25.0), gap: c(6, 25.0, 120.0), angle: c(7, -60.0, 60.0), hole: 0.0, ..opts(p) };
            let f = fill(&o).unwrap_or_else(|e| panic!("{o:?}: {e}"));
            assert!(f.loose == 0 && f.openings > 0, "{o:?} {} {}", f.loose, f.openings);
        }
    }

    #[test]
    fn straight_bars_share_the_gap_evenly() {
        let f = fill(&opts("bars")).unwrap();
        // 820 mm frei: 10 Stäbe, 11 Lücken
        assert!((f.gap.unwrap() - 680.0 / 11.0).abs() < 1e-9 && f.openings == 11, "{f:?}");
        assert!((thinnest(&f.area).unwrap().0 - 14.0).abs() < 0.01);
        // Rahmen 40 rundherum plus Stäbe 620 hoch, 3 mm Stahl
        let mm2 = 900.0 * 700.0 - 820.0 * 620.0 + 10.0 * 14.0 * 620.0 - 4.0 * PI * 20.25;
        assert!((weight(&f.area, 3.0)[0] - mm2 * 3.0 * 7.85e-6).abs() < 0.01);
    }
}
