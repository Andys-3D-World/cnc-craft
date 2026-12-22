//! SEITE DES EINRICHTEBLATTS als Text: HTML (alle Namen maskiert), Bild der Schnitte und Bild „Zusammenbau“ als SVG.
//! Dieselbe Seite steht im Fenster (src-ui/sheetw.rs) und in der gespeicherten Datei; sie braucht kein Skript und keine
//! Datei von außen.
use crate::jsmath::{js_num, js_round, to_fixed};
use serde::Deserialize;
use std::collections::HashMap;

/// Übersetzte Texte sheet.* (fehlt einer, steht sein Schlüssel da)
#[derive(Deserialize, Default)]
#[serde(transparent)]
pub struct Texts(pub HashMap<String, String>);
impl Texts {
    fn t(&self, k: &str) -> String {
        self.0.get(k).cloned().unwrap_or_else(|| k.to_string())
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Tool {
    no: String,
    name: String,
    dia: String,
    #[serde(rename = "type")]
    kind: String,
    len: String,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Op {
    label: String,
    depth: Option<f64>,
    feed: Option<f64>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Change {
    code: String,
    note: String,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Asm {
    title: String,
    intro: String,
    svg: String,
    head: Vec<String>,
    rows: Vec<Vec<String>>,
    steps: Vec<String>,
    notes: Vec<String>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Side {
    name: String,
    time: String,
    part_size: String,
    tools: Vec<Tool>,
    ops: Vec<Op>,
    changes: Vec<Change>,
    warnings: Vec<String>,
    svg: String,
    skin: Option<String>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Pin {
    no: String,
    x: String,
    y: String,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Two {
    rows: Vec<(String, String)>,
    steps: Vec<String>,
    sides: Vec<Side>,
    pins: Vec<Pin>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Data {
    title: String,
    date: String,
    tools: Vec<Tool>,
    tools_note: String,
    stock: String,
    part_size: String,
    time: String,
    time_basis: String,
    zero: String,
    zero_z: String,
    wcs: String,
    ops: Vec<Op>,
    changes: Vec<Change>,
    warnings: Vec<String>,
    zones: Vec<String>,
    svg: String,
    skin: Option<String>,
    two: Option<Two>,
    assembly: Option<Asm>,
}

/// fremden Text fürs HTML entschärfen
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn num(v: Option<f64>, dec: usize) -> String {
    v.map(|v| if v.is_finite() && v.abs() >= 1e21 { js_num(v) } else { to_fixed(v, dec) }).unwrap_or_else(|| "–".into())
}

/// Die Seite (ohne Kopf). tx: Texte sheet.* (übersetzt)
pub fn html(d: &Data, tx: &Texts) -> String {
    let t = |k: &str| esc(&tx.t(k));
    let row = |k: &str, v: &str| format!("<tr><th>{}</th><td>{}</td></tr>", esc(k), esc(v));
    let list = |a: &[String]| {
        format!(
            "<ul>{}</ul>",
            a.iter()
                .map(|s| format!("<li>{}</li>", esc(s)))
                .collect::<String>()
        )
    };
    let ops_table = |a: &[Op]| {
        if a.is_empty() {
            return "<p>–</p>".to_string();
        }
        format!(
            "<table><thead><tr><th>#</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>{}</tbody></table>",
            t("sheet.opName"),
            t("sheet.opDepth"),
            t("sheet.opFeed"),
            a.iter()
                .enumerate()
                .map(|(i, o)| format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    i + 1,
                    if o.label.is_empty() { t("sheet.wholeJob") } else { esc(&o.label) },
                    num(o.depth, 2),
                    num(o.feed, 0)
                ))
                .collect::<String>()
        )
    };
    let tools_table = |a: &[Tool], none: String| {
        if a.is_empty() {
            return none;
        }
        format!(
            "<table><thead><tr><th>{}</th><th>{}</th><th>Ø</th><th>{}</th><th>{}</th></tr></thead><tbody>{}</tbody></table>",
            t("sheet.toolNo"),
            t("sheet.toolName"),
            t("sheet.toolType"),
            t("sheet.toolLen"),
            a.iter()
                .map(|x| format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    esc(&x.no),
                    esc(&x.name),
                    esc(&x.dia),
                    esc(&x.kind),
                    esc(&x.len)
                ))
                .collect::<String>()
        )
    };
    let changes = |a: &[Change]| {
        list(
            &a.iter()
                .map(|c| {
                    if c.note.is_empty() {
                        c.code.clone()
                    } else {
                        format!("{} – {}", c.code, c.note)
                    }
                })
                .collect::<Vec<_>>(),
        )
    };
    let asm = d.assembly.as_ref().map_or(String::new(), |a| {
        format!(
            "\n<div class=\"asm\"><h2 class=\"side\">{}</h2><p>{}</p>\n{}\n<table><thead><tr>{}</tr></thead><tbody>{}</tbody></table>\n{}\n{}</div>",
            esc(&a.title),
            esc(&a.intro),
            if a.svg.is_empty() { String::new() } else { format!("<div class=\"asm-pic\">{}</div>", a.svg) },
            a.head.iter().map(|x| format!("<th>{}</th>", esc(x))).collect::<String>(),
            a.rows
                .iter()
                .map(|r| format!("<tr>{}</tr>", r.iter().map(|x| format!("<td>{}</td>", esc(x))).collect::<String>()))
                .collect::<String>(),
            if a.steps.is_empty() {
                String::new()
            } else {
                format!("<ol>{}</ol>", a.steps.iter().map(|s| format!("<li>{}</li>", esc(s))).collect::<String>())
            },
            if a.notes.is_empty() { String::new() } else { format!("<h3 class=\"warn\">{}</h3>{}", t("sheet.warnings"), list(&a.notes)) }
        )
    });
    let zones = if d.zones.is_empty() {
        String::new()
    } else {
        format!("<h2>{}</h2>{}", t("sheet.zones"), list(&d.zones))
    };
    let warns = if d.warnings.is_empty() {
        String::new()
    } else {
        format!(
            "<h2 class=\"warn\">{}</h2>{}",
            t("sheet.warnings"),
            list(&d.warnings)
        )
    };
    if let Some(w) = &d.two {
        let rows = row(&tx.t("sheet.stock"), &d.stock)
            + &w.rows.iter().map(|r| row(&r.0, &r.1)).collect::<String>()
            + &row(&tx.t("sheet.wcs"), &d.wcs)
            + &row(&tx.t("sheet.timeBasis"), &d.time_basis);
        let pins = if w.pins.is_empty() {
            String::new()
        } else {
            format!(
                "<h2>{}</h2><table><thead><tr><th>#</th><th>X</th><th>Y</th></tr></thead><tbody>{}</tbody></table>",
                t("sheet.two.pins"),
                w.pins.iter().map(|p| format!("<tr><td>{}</td><td>{}</td><td>{}</td></tr>", esc(&p.no), esc(&p.x), esc(&p.y))).collect::<String>()
            )
        };
        let sides = w
            .sides
            .iter()
            .map(|sd| {
                format!(
                    "<h2 class=\"side\">{}</h2>\n<div class=\"two\"><div><table>{}</table>\n<h3>{}</h3>{}</div>{}</div>\n<h3>{}</h3>{}\n{}\n{}",
                    esc(&sd.name),
                    row(&tx.t("sheet.part"), &sd.part_size)
                        + &row(&tx.t("sheet.time"), &sd.time)
                        + &sd.skin.as_ref().filter(|s| !s.is_empty()).map_or(String::new(), |s| row(&tx.t("sheet.skin"), s)),
                    t("sheet.tools"),
                    tools_table(&sd.tools, "<p>–</p>".into()),
                    if sd.svg.is_empty() { String::new() } else { format!("<div class=\"pic\">{}</div>", sd.svg) },
                    t("sheet.ops"),
                    ops_table(&sd.ops),
                    if sd.changes.is_empty() { String::new() } else { format!("<h3>{}</h3>{}", t("sheet.changes"), changes(&sd.changes)) },
                    if sd.warnings.is_empty() {
                        String::new()
                    } else {
                        format!("<h3 class=\"warn\">{}</h3>{}", t("sheet.warnings"), list(&sd.warnings))
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        return format!(
            "<h1>{}</h1><p class=\"sub\">{}</p>\n<h2>{}</h2><table>{rows}</table>\n{pins}\n<h2>{}</h2><ol>{}</ol>\n{sides}\n{zones}\n{warns}{asm}",
            esc(&d.title),
            esc(&d.date),
            t("sheet.setup"),
            t("sheet.two.steps"),
            w.steps.iter().map(|s| format!("<li>{}</li>", esc(s))).collect::<String>()
        );
    }
    let rows = row(&tx.t("sheet.stock"), &d.stock)
        + &d.skin
            .as_ref()
            .filter(|s| !s.is_empty())
            .map_or(String::new(), |s| row(&tx.t("sheet.skin"), s))
        + &row(&tx.t("sheet.part"), &d.part_size)
        + &row(&tx.t("sheet.zero"), &d.zero)
        + &row(&tx.t("sheet.zeroZ"), &d.zero_z)
        + &row(&tx.t("sheet.wcs"), &d.wcs)
        + &row(&tx.t("sheet.time"), &d.time)
        + &row(&tx.t("sheet.timeBasis"), &d.time_basis);
    format!(
        "<h1>{}</h1><p class=\"sub\">{}</p>\n<div class=\"two\"><div><h2>{}</h2><table>{rows}</table></div>{}</div>\n<h2>{}</h2>{}\n<h2>{}</h2>{}\n{}\n{zones}\n{warns}{asm}",
        esc(&d.title),
        esc(&d.date),
        t("sheet.setup"),
        if d.svg.is_empty() { String::new() } else { format!("<div class=\"pic\">{}</div>", d.svg) },
        t("sheet.tools"),
        tools_table(&d.tools, format!("<p>{}</p>", esc(&d.tools_note))),
        t("sheet.ops"),
        ops_table(&d.ops),
        if d.changes.is_empty() { String::new() } else { format!("<h2>{}</h2>{}", t("sheet.changes"), changes(&d.changes)) }
    )
}

/// Aussehen der Seite – dieselben Regeln im Fenster und in der gespeicherten Datei
pub const CSS: &str = r#"
.setup-sheet{background:#fff;color:#111;font:13px/1.4 -apple-system,"Segoe UI",Roboto,Arial,sans-serif;padding:18px 22px;max-width:190mm;margin:0 auto;}
.setup-sheet h1{font-size:20px;margin:0;color:#111;}
.setup-sheet h2{font-size:14px;margin:14px 0 4px;border-bottom:1px solid #999;color:#111;}
.setup-sheet h2.warn,.setup-sheet h3.warn{color:#b00;}
.setup-sheet h2.side{font-size:16px;margin-top:20px;border-bottom:2px solid #111;}
.setup-sheet h3{font-size:13px;margin:10px 0 3px;color:#111;}
.setup-sheet ol{margin:2px 0;padding-left:20px;}
.setup-sheet .sub{margin:0 0 6px;color:#555;}
.setup-sheet table{border-collapse:collapse;width:100%;}
.setup-sheet th,.setup-sheet td{border:1px solid #bbb;padding:2px 6px;text-align:left;vertical-align:top;color:#111;background:#fff;font-weight:normal;}
.setup-sheet thead th,.setup-sheet tbody th{background:#eee;}
.setup-sheet ul{margin:2px 0;padding-left:18px;}
.setup-sheet .two{display:flex;gap:12px;align-items:flex-start;}
.setup-sheet .two>div:first-child{flex:1;}
.setup-sheet .pic{width:45%;border:1px solid #bbb;padding:4px;}
.setup-sheet .pic svg{display:block;width:100%;height:auto;max-height:70mm;}
.setup-sheet .asm{break-before:page;page-break-before:always;}
.setup-sheet .asm-pic{border:1px solid #bbb;padding:6px;margin:6px 0;}
.setup-sheet .asm-pic svg{display:block;width:100%;height:auto;max-height:150mm;}
"#;

/// Ganze HTML-Datei zum Speichern
pub fn document(body: &str, title: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>{CSS}</style></head><body><div class=\"setup-sheet\">{body}</div></body></html>",
        esc(title)
    )
}

#[derive(Deserialize, Clone, Copy)]
pub struct P {
    pub x: f64,
    pub y: f64,
}
/// Sperrzone
#[derive(Deserialize)]
pub struct Zone {
    pub pts: Vec<P>,
}
#[derive(Deserialize)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
#[derive(Deserialize)]
struct Line {
    along: String,
    at: f64,
}
#[derive(Deserialize)]
struct PinMark {
    x: f64,
    y: f64,
    r: f64,
}
/// Zweiseitig fräsen: Rohteil, Wendelinie und Passstifte im Bild (mm, wie im G-Code)
#[derive(Deserialize)]
pub struct Marks {
    rect: Rect,
    line: Line,
    pins: Vec<PinMark>,
}

/// Math.min / Math.max (NaN gewinnt)
fn lo(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}
fn hi(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}
/// Zahl mit höchstens zwei Stellen
fn n2(v: f64) -> String {
    js_num(js_round(v * 100.0) / 100.0)
}

/// Bild der Schnitte als SVG (y nach oben). segs: je Schnitt x0, y0, x1, y1; höchstens max_segs Strecken, damit die Seite
/// klein bleibt. Ohne Schnitte, Sperrzonen und Rohteil: leer
pub fn job_svg(segs: &[[f64; 4]], zones: &[Zone], max_segs: f64, marks: Option<&Marks>) -> String {
    let n = n2;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for s in segs {
        x0 = lo(lo(x0, s[0]), s[2]);
        x1 = hi(hi(x1, s[0]), s[2]);
        y0 = lo(lo(y0, s[1]), s[3]);
        y1 = hi(hi(y1, s[1]), s[3]);
    }
    for p in zones.iter().flat_map(|z| &z.pts) {
        x0 = lo(x0, p.x);
        x1 = hi(x1, p.x);
        y0 = lo(y0, p.y);
        y1 = hi(y1, p.y);
    }
    if let Some(m) = marks {
        x0 = lo(x0, m.rect.x);
        x1 = hi(x1, m.rect.x + m.rect.w);
        y0 = lo(y0, m.rect.y);
        y1 = hi(y1, m.rect.y + m.rect.h);
    }
    if x0 == f64::INFINITY {
        return String::new();
    }
    let (w, h) = (hi(x1 - x0, 1.0), hi(y1 - y0, 1.0));
    let big = hi(w, h);
    let pad = big * 0.03;
    let fy = |y: f64| y1 - y;
    let step = hi(1.0, (segs.len() as f64 / max_segs).ceil()) as usize;
    let mut d = String::new();
    for s in segs.iter().step_by(step.max(1)) {
        d += &format!("M{} {}L{} {}", n(s[0]), n(fy(s[1])), n(s[2]), n(fy(s[3])));
    }
    let zp: String = zones
        .iter()
        .map(|z| {
            format!(
                "<polygon points=\"{}\" fill=\"rgba(220,40,40,.15)\" stroke=\"#c22\" stroke-dasharray=\"{}\" stroke-width=\"{}\"/>",
                z.pts.iter().map(|p| format!("{},{}", n(p.x), n(fy(p.y)))).collect::<Vec<_>>().join(" "),
                n(big / 60.0),
                n(big / 400.0)
            )
        })
        .collect();
    let mut mk = String::new();
    if let Some(m) = marks {
        let (sw, dash, gap, r, l) = (n(big / 350.0), n(big / 70.0), n(big / 200.0), &m.rect, &m.line);
        mk += &format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#a60\" stroke-width=\"{sw}\" stroke-dasharray=\"{dash}\"/>",
            n(r.x),
            n(fy(r.y + r.h)),
            n(r.w),
            n(r.h)
        );
        let (ax, ay, bx, by) = if l.along == "y" { (l.at, r.y + r.h, l.at, r.y) } else { (r.x, l.at, r.x + r.w, l.at) };
        mk += &format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#06c\" stroke-width=\"{sw}\" stroke-dasharray=\"{dash} {gap}\"/>",
            n(ax),
            n(fy(ay)),
            n(bx),
            n(fy(by))
        );
        for (i, p) in m.pins.iter().enumerate() {
            let rr = hi(p.r, big / 120.0);
            mk += &format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#fc6\" stroke=\"#a60\" stroke-width=\"{sw}\"/><text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"#a60\">{}</text>",
                n(p.x),
                n(fy(p.y)),
                n(rr),
                n(p.x + rr * 1.4),
                n(fy(p.y)),
                n(big / 28.0),
                i + 1
            );
        }
    }
    format!(
        "{}{zp}{mk}<path d=\"{d}\" fill=\"none\" stroke=\"#111\" stroke-width=\"{}\" stroke-linejoin=\"round\"/></svg>",
        open_svg(x0 - pad, pad, w, h),
        n(big / 500.0)
    )
}

fn open_svg(x: f64, pad: f64, w: f64, h: f64) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" role=\"img\">",
        n2(x),
        n2(-pad),
        n2(w + 2.0 * pad),
        n2(h + 2.0 * pad)
    )
}

/// Großes Teil teilen: ein Stück (region = Flächen aus Außenring und Löchern)
#[derive(Deserialize)]
pub struct AsmPiece {
    pub name: String,
    pub region: Vec<Vec<Vec<[f64; 2]>>>,
}

/// Bild des ganzen Teils mit seinen Stücken und Namen (mm, Y nach oben); die Lücke zwischen den Stücken ist die Fuge.
/// current = Stück dieses Blattes, wird hervorgehoben
pub fn assembly_svg(pieces: &[AsmPiece], current: Option<&str>) -> String {
    let n = n2;
    let bounds = |rings: &mut dyn Iterator<Item = &Vec<Vec<[f64; 2]>>>| {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for &[x, y] in rings.filter_map(|poly| poly.first()).flatten() {
            if x < b[0] { b[0] = x; }
            if x > b[2] { b[2] = x; }
            if y < b[1] { b[1] = y; }
            if y > b[3] { b[3] = y; }
        }
        b
    };
    let [x0, y0, x1, y1] = bounds(&mut pieces.iter().flat_map(|p| &p.region));
    if x0 == f64::INFINITY {
        return String::new();
    }
    let (w, h) = (hi(x1 - x0, 1.0), hi(y1 - y0, 1.0));
    let big = hi(w, h);
    let pad = big * 0.03;
    let fy = |y: f64| y1 - y;
    let sw = n(big / 450.0);
    let mut body = String::new();
    for p in pieces {
        let mut d = String::new();
        for ring in p.region.iter().flatten() {
            d += "M";
            d += &ring.iter().map(|q| format!("{} {}", n(q[0]), n(fy(q[1])))).collect::<Vec<_>>().join("L");
            d += "Z";
        }
        let fill = if Some(p.name.as_str()) == current { "#ffd58a" } else { "#f1f1f1" };
        body += &format!("<path d=\"{d}\" fill=\"{fill}\" fill-rule=\"evenodd\" stroke=\"#111\" stroke-width=\"{sw}\" stroke-linejoin=\"round\"/>");
    }
    // Namen: in die Mitte des größten Teils jedes Stücks, Schrift passend zur kleineren Seite
    for p in pieces {
        let mut best: Option<(f64, f64, f64)> = None;
        for poly in &p.region {
            let [x0, y0, x1, y1] = bounds(&mut std::iter::once(poly));
            let s = (x1 - x0) * (y1 - y0);
            if best.is_none_or(|b| s > b.2) {
                best = Some(((x0 + x1) / 2.0, (y0 + y1) / 2.0, s));
            }
        }
        let Some((x, y, _)) = best else { continue };
        let fs = hi(w.min(h) / 9.0, big / 40.0);
        let weight = if Some(p.name.as_str()) == current { "bold" } else { "normal" };
        let name: String = p.name.chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect();
        body += &format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"{}\" font-family=\"Arial, sans-serif\" font-weight=\"{weight}\" text-anchor=\"middle\" dominant-baseline=\"central\" fill=\"#111\">{name}</text>",
            n(x),
            n(fy(y)),
            n(fs)
        );
    }
    format!("{}{body}</svg>", open_svg(x0 - pad, pad, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_text_is_escaped_and_the_picture_is_small() {
        let evil = "<img src=x onerror='alert(1)'>";
        let d = Data { title: evil.into(), ops: vec![Op { label: evil.into(), depth: Some(-1.0), feed: None }], ..Default::default() };
        let page = document(&html(&d, &Texts::default()), evil);
        assert!(!page.contains("<img") && page.contains("&lt;img src=x onerror=&#39;"), "{page}");
        let segs: Vec<[f64; 4]> = (0..20000).map(|i| [f64::from(i), 0.0, f64::from(i), 1.0]).collect();
        assert_eq!(job_svg(&segs, &[], 6000.0, None).matches('M').count(), 5000);
        assert_eq!(job_svg(&[], &[], 6000.0, None), "");
        let p = [AsmPiece { name: "A<1".into(), region: vec![vec![vec![[0.0, 0.0], [90.0, 0.0], [90.0, 45.0]]]] }];
        let svg = assembly_svg(&p, Some("A<1"));
        assert!(svg.contains(">A1</text>") && svg.contains("M0 45L90 45L90 0Z") && svg.contains("#ffd58a"), "{svg}");
    }
}
