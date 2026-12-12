type XY = [f64; 2];

/// Vorgaben wie DEF in nameGen.ts (read() fällt auf diese zurück)
const DEF_HEIGHT: f64 = 25.0;
const DEF_BAR: f64 = 4.0;
const DEF_OUTLINE: f64 = 2.5;
const DEF_HOLE: f64 = 4.0;

/// Symbol am Namen (NameSym)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Sym {
    id: String,
    a: f64,
    x: f64,
    y: f64,
    s: f64,
    r: f64,
}

/// Werte in der Reihenfolge von read() in nameGen.ts (so werden sie gespeichert)
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    text: String,
    font: String,
    bold: bool,
    height: f64,
    spacing: f64,
    connect: String,
    bar: f64,
    outline: f64,
    inner: String,
    syms: Vec<Sym>,
    hanger: String,
    hole_d: f64,
    score: bool,
    thicken: f64,
    width: f64,
    own: Vec<Vec<XY>>,
}

/// NameResult
#[derive(Clone, Debug)]
struct Res {
    cut: Multi,
    engrave: Multi,
    top: Multi,
    syms: Vec<Multi>,
    origin_r: f64,
    unit: f64,
    lines: Vec<ScoreLine>,
    lines_top: bool,
    pieces: usize,
    w: f64,
    h: f64,
    open_font: bool,
}
impl PartialEq for Res {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

/// Ergebnis einer Rechnung: es fehlt noch Schrift (Art "G"/"T" und Textparameter), Fehler oder fertig
enum Out {
    Need(String, String),
    Fail,
    Done(Res),
}

/// nachgezeichnete Schrift: Buchstaben einzeln (None = Einzellinien-Schrift) bzw. ganzer Text
#[derive(Clone, Debug, Default)]
struct Traced {
    glyphs: HashMap<String, Option<Vec<Multi>>>,
    text: HashMap<String, (Multi, bool)>,
}

fn pts_ring(p: &[Pt]) -> Vec<XY> {
    p.iter().map(|q| [q.x, q.y]).collect()
}
fn disk(cx: f64, cy: f64, r: f64) -> Multi {
    vec![vec![pts_ring(&make_ellipse_points(cx, cy, r, r))]]
}
fn rbox(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Multi {
    vec![vec![pts_ring(&make_rect_points(x0, y0, x1, y1, r))]]
}
fn diff(a: &Multi, b: &Multi) -> Result<Multi, String> {
    if !a.is_empty() && !b.is_empty() { polyclip::run(Op::Difference, &[a.clone(), b.clone()]) } else { Ok(a.clone()) }
}
/// nur die Außenkonturen (Innenräume gefüllt)
fn solid(m: &Multi) -> Result<Multi, String> {
    union(&m.iter().filter_map(|p| p.first().map(|r| vec![vec![r.clone()]])).collect::<Vec<Multi>>())
}
/// winzige Löcher füllen
fn drop_pinholes(m: &Multi, min_area: f64) -> Multi {
    let area = |r: &[XY]| {
        let mut a = 0.0;
        let n = r.len();
        let mut j = n.wrapping_sub(1);
        for i in 0..n {
            a += r[j][0] * r[i][1] - r[i][0] * r[j][1];
            j = i;
        }
        (a / 2.0).abs()
    };
    m.iter().map(|p| {
        let mut q = vec![p[0].clone()];
        q.extend(p[1..].iter().filter(|h| area(h) >= min_area).cloned());
        q
    }).collect()
}
/// Grundlinie: Median der Unterkanten
fn baseline_of(m: &Multi) -> f64 {
    let mut ys: Vec<f64> = m.iter().map(|p| p.first().map(|r| r.iter().fold(f64::INFINITY, |a, q| mn(a, q[1]))).unwrap_or(f64::INFINITY)).filter(|y| y.is_finite()).collect();
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if ys.is_empty() { 0.0 } else { ys[ys.len() / 2] }
}
/// Fläche auf Höhe h bringen, unten links bei (x, y)
fn fit(m: &Multi, x: f64, y: f64, h: f64) -> Multi {
    let b = bounds(m);
    let k = h / mx(1e-6, b.y1 - b.y0);
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&[px, py]| [x + (px - b.x0) * k, y + (py - b.y0) * k]).collect()).collect()).collect()
}
fn xor_all(rings: &[Vec<XY>]) -> Result<Multi, String> {
    if rings.len() == 1 {
        return Ok(vec![vec![rings[0].clone()]]);
    }
    polyclip::run(Op::Xor, &rings.iter().map(|r| vec![vec![r.clone()]]).collect::<Vec<Multi>>())
}
fn count_pieces(m: &Multi) -> usize {
    m.iter().filter(|p| p.first().map(|r| r.len() >= 3).unwrap_or(false)).count()
}

/// Textparameter wie TextParams in buildAt() (als Schlüssel und für das Fenster)
fn tp_of(o: &Opts) -> String {
    let mut text = String::new();
    for (i, part) in o.text.split('\n').enumerate() {
        if i > 0 {
            text = text.trim_end().to_string();
            text.push(' ');
            text.push_str(part.trim_start());
        } else {
            text.push_str(part);
        }
    }
    let text = text.trim();
    json!({ "text": if text.is_empty() { " " } else { text }, "font": o.font, "heightMm": o.height, "bold": o.bold, "italic": false,
        "align": "left", "lineSpacing": 170, "letterSpacing": o.spacing })
    .to_string()
}

fn build_at(o: &Opts, tr: &Traced, sym_area: &dyn Fn(&str) -> Multi) -> Out {
    let tp = tp_of(o);
    macro_rules! tryf {
        ($e:expr) => {
            match $e {
                Ok(v) => v,
                Err(_) => return Out::Fail,
            }
        };
    }
    let mut glyphs: Vec<Multi> = Vec::new();
    if o.score || o.thicken > 0.0 {
        match tr.glyphs.get(&tp) {
            None => return Out::Need("G".into(), tp),
            Some(g) => {
                if let Some(g) = g {
                    glyphs = g.iter().filter(|m| !m.is_empty()).map(|m| if o.thicken > 0.0 { grow(m, o.thicken, true) } else { m.clone() }).collect();
                }
            }
        }
    }
    let mut open_font = false;
    let letters: Multi = if !glyphs.is_empty() {
        tryf!(union(&glyphs))
    } else {
        let Some((area, open)) = tr.text.get(&tp) else { return Out::Need("T".into(), tp) };
        open_font = *open;
        let mut l = area.clone();
        if l.len() > 1 {
            l = tryf!(union(&[l]));
        }
        if o.thicken > 0.0 && !open_font {
            l = grow(&l, o.thicken, true);
        }
        l
    };
    let empty = Res { cut: vec![], engrave: vec![], top: vec![], syms: vec![], origin_r: 0.0, unit: 1.0, lines: vec![], lines_top: false, pieces: 0, w: 0.0, h: 0.0, open_font };
    if letters.is_empty() {
        return Out::Done(empty);
    }
    let lb = bounds(&letters);
    let base = baseline_of(&letters);
    let big_h = o.height;
    let (mut engrave, mut top): (Multi, Multi) = (vec![], vec![]);
    let (mut scores, mut lines): (Vec<ScoreLine>, Vec<ScoreLine>) = (vec![], vec![]);
    let mut hole: Multi = vec![];
    let mut sym_areas: Vec<Multi> = Vec::new();
    for q in &o.syms {
        let x = (if q.a != 0.0 { lb.x1 } else { lb.x0 }) + q.x * big_h;
        let y = base + q.y * big_h;
        let h = mx(0.1, q.s) * big_h;
        let raw = if q.id == "own" {
            if o.own.is_empty() { vec![] } else { tryf!(xor_all(&o.own)) }
        } else {
            sym_area(&q.id)
        };
        let shaped = if raw.is_empty() { raw } else { fit(&raw, x, y, h) };
        sym_areas.push(rotate_area(&shaped, q.r));
    }
    let mut parts: Vec<Multi> = vec![letters.clone()];
    parts.extend(sym_areas.iter().cloned());
    let sb = bounds(&tryf!(union(&parts)));
    let (x0, x1) = (sb.x0, sb.x1);
    if o.score && !glyphs.is_empty() {
        let mut all = glyphs.clone();
        all.extend(sym_areas.iter().cloned());
        scores = tryf!(overlap_scores(&all, 0.3, 0.8));
    }
    if o.connect == "baseline" {
        let bh = mx(0.5, o.bar);
        parts.push(rbox(x0 + bh / 2.0, base - bh * 0.6, x1 - bh / 2.0, base + bh * 0.4, bh / 2.0));
    }
    let mut shape = drop_pinholes(&tryf!(union(&parts)), mx(1.0, (big_h * 0.08).powi(2)));
    if o.connect == "outline" {
        engrave = if o.inner == "engrave" { shape.clone() } else { vec![] };
        if o.inner == "layer" {
            top = shape.clone();
        }
        if o.inner == "score" {
            lines = outline_lines(&shape);
            lines.extend(scores.iter().cloned());
        } else if o.inner == "layer" {
            lines = scores.clone();
        }
        let outer = tryf!(solid(&grow(&shape, mx(0.3, o.outline), false)));
        shape = if o.inner == "cut" { tryf!(diff(&outer, &tryf!(solid(&shape)))) } else { outer };
    } else {
        lines = scores.clone();
    }
    // Aufhänger
    let b = bounds(&shape);
    let r_in = mx(0.5, o.hole_d / 2.0);
    let r_out = r_in + mx(1.5, big_h * 0.08);
    let mid_y = base + big_h * 0.5;
    if o.hanger == "ringLeft" {
        let cx = b.x0 - r_out + r_out * 0.45;
        shape = tryf!(union(&[shape, disk(cx, mid_y, r_out)]));
        hole = disk(cx, mid_y, r_in);
    } else if o.hanger == "ringTop" {
        let mut hi = [(b.x0 + b.x1) / 2.0, b.y1];
        for poly in &shape {
            for q in poly.first().map(|r| r.as_slice()).unwrap_or(&[]) {
                if q[1] > hi[1] - 1e-9 {
                    hi = *q;
                }
            }
        }
        let (cx, cy) = (hi[0], hi[1] + r_out - r_out * 0.45);
        shape = tryf!(union(&[shape, disk(cx, cy, r_out)]));
        hole = disk(cx, cy, r_in);
    } else if o.hanger == "hole" {
        let mut x_in = f64::INFINITY;
        for poly in &shape {
            for rg in poly {
                let n = rg.len();
                let mut j = n.wrapping_sub(1);
                for i in 0..n {
                    let ([ax, ay], [bx, by]) = (rg[j], rg[i]);
                    if (ay > mid_y) != (by > mid_y) {
                        let x = ax + ((mid_y - ay) * (bx - ax)) / (by - ay);
                        x_in = mn(x_in, x);
                    }
                    j = i;
                }
            }
        }
        hole = disk((if x_in.is_finite() { x_in } else { b.x0 }) + r_out, mid_y, r_in);
    }
    let cut = tryf!(diff(&shape, &hole));
    let engrave = tryf!(diff(&engrave, &hole));
    let top = tryf!(diff(&top, &hole));
    let lines_top = !top.is_empty();
    let lines = clip_lines(&lines, if lines_top { &top } else { &cut }, 0.2);
    let all = bounds(&tryf!(union(&[cut.clone(), engrave.clone(), top.clone()])));
    let pieces = count_pieces(&cut);
    Out::Done(Res { cut, engrave, top, syms: sym_areas, origin_r: lb.x1, unit: big_h, lines, lines_top, pieces, w: all.x1 - all.x0, h: all.y1 - all.y0, open_font })
}

/// buildName(): mit fertiger Breite zweimal rechnen und genau skalieren
fn build_name(o: &Opts, tr: &Traced, sym_area: &dyn Fn(&str) -> Multi) -> Out {
    let r1 = match build_at(o, tr, sym_area) {
        Out::Done(r) => r,
        other => return other,
    };
    if !(o.width > 0.0) || !(r1.w > 0.0) {
        return Out::Done(r1);
    }
    let k1 = o.width / r1.w;
    let o2 = Opts { height: o.height * k1, spacing: o.spacing * k1, ..o.clone() };
    let r = match build_at(&o2, tr, sym_area) {
        Out::Done(r) => r,
        other => return other,
    };
    if !(r.w > 0.0) {
        return Out::Done(r);
    }
    let k = o.width / r.w;
    Out::Done(Res {
        cut: scale_area(&r.cut, k),
        engrave: scale_area(&r.engrave, k),
        top: scale_area(&r.top, k),
        lines: scale_lines(&r.lines, k),
        syms: r.syms.iter().map(|m| scale_area(m, k)).collect(),
        origin_r: r.origin_r * k,
        unit: r.unit * k,
        w: r.w * k,
        h: r.h * k,
        ..r
    })
}

