//! ZUSCHNITTPLAN ZUM DRUCKEN – der Plan (Übersicht, Teileliste, je Platte ein Bild mit den Schnitten) und die Etiketten
//! für die Teile, beides als eine HTML-Datei ohne Skript und ohne Datei von außen. Alle Namen maskiert (sheetpage::esc).
use crate::panelplan::{cut_steps, sides, Grain, Input, Plan, Sheet};
use crate::sheetpage::esc;

/// Texte pnl.* (schon übersetzt)
pub type Tr<'a> = &'a dyn Fn(&str) -> String;

pub struct Page<'a> {
    pub title: &'a str,
    pub date: &'a str,
    /// Übersicht: Zeilen (Name, Wert), schon fertig
    pub facts: &'a [(String, String)],
    pub tr: Tr<'a>,
    /// Maß als Text, ohne Einheit
    pub len: &'a dyn Fn(f64) -> String,
    pub unit: &'a str,
}

/// so klein, dass ein Rest nicht mehr der Rede wert ist (mm, kürzere Seite)
pub const REST_MIN: f64 = 80.0;

/// Farbe einer Teile-Zeile (hell, dunkle Schrift passt darauf)
pub fn color(i: usize) -> [u8; 3] {
    // goldener Winkel: benachbarte Zeilen liegen im Farbkreis weit auseinander
    let h = (i as f64 * 137.508 + 205.0) % 360.0 / 60.0;
    let (c, m) = (0.34, 0.63);
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as usize {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r, g, b].map(|v: f64| ((v + m) * 255.0).round() as u8)
}
fn hex(i: usize) -> String {
    let [r, g, b] = color(i);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn n2(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Name einer Zeile, ohne Namen „Teil 3“
pub fn part_name(inp: &Input, i: usize, tr: Tr) -> String {
    let n = inp.parts.get(i).map_or("", |p| p.name.trim());
    if n.is_empty() { format!("{} {}", tr("pnl.part"), i + 1) } else { n.into() }
}
pub fn board_name(inp: &Input, i: usize, tr: Tr) -> String {
    let b = inp.boards.get(i);
    let n = b.map_or("", |b| b.name.trim());
    if n.is_empty() { tr(if b.is_some_and(|b| b.rest) { "pnl.rest" } else { "pnl.board" }) } else { n.into() }
}
/// „2“ oder „2–4“
pub fn numbers(s: &Sheet) -> String {
    if s.n > 1 { format!("{}–{}", s.no, s.no + s.n - 1) } else { s.no.to_string() }
}

/// Schriftgröße, mit der `text` in `w` × `h` passt (geschätzt: 0,56 je Zeichen)
pub fn font_for(text: &str, w: f64, h: f64, most: f64) -> f64 {
    (w / (text.chars().count().max(1) as f64 * 0.56)).min(h).min(most)
}

/// Bild einer Platte als SVG (y nach oben), mit Teilen, Kantenband, Resten und den Nummern der Schnitte
pub fn sheet_svg(inp: &Input, s: &Sheet, pg: &Page) -> String {
    let b = &inp.boards[s.board];
    let (w, h) = (b.l, b.w);
    let big = w.max(h);
    let (pad, sw) = (big * 0.012, big / 900.0);
    let fy = |y: f64| h - y;
    let size = |a: f64, c: f64| format!("{} × {}", (pg.len)(a), (pg.len)(c));
    let text = |x: f64, y: f64, f: f64, turn: bool, bold: bool, t: &str| {
        let r = if turn { format!(" transform=\"rotate(-90 {} {})\"", n2(x), n2(y)) } else { String::new() };
        format!("<text x=\"{}\" y=\"{}\" font-size=\"{}\"{r}{}>{}</text>", n2(x), n2(y), n2(f), if bold { " font-weight=\"bold\"" } else { "" }, esc(t))
    };
    let mut o = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" font-family=\"Arial, sans-serif\" text-anchor=\"middle\" dominant-baseline=\"central\" fill=\"#111\">", n2(-pad), n2(-pad), n2(w + 2.0 * pad), n2(h + 2.0 * pad));
    o += &format!("<rect width=\"{}\" height=\"{}\" fill=\"{}\" stroke=\"#111\" stroke-width=\"{}\"/>", n2(w), n2(h), if inp.opts.shear() { "#e6eaee" } else { "#f6eddc" }, n2(sw * 1.5));
    for r in s.rests.iter().filter(|r| r.dx.min(r.dy) >= REST_MIN) {
        o += &format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#fff\" stroke=\"#999\" stroke-width=\"{}\" stroke-dasharray=\"{}\"/>", n2(r.x), n2(fy(r.y + r.dy)), n2(r.dx), n2(r.dy), n2(sw), n2(sw * 8.0));
        let (t, turn) = (size(r.dx, r.dy), r.dy > r.dx * 1.5);
        let (a, c) = if turn { (r.dy, r.dx) } else { (r.dx, r.dy) };
        o += &text(r.x + r.dx / 2.0, fy(r.y + r.dy / 2.0), font_for(&t, a * 0.8, c * 0.4, big / 60.0), turn, false, &t);
    }
    for t in &s.items {
        let (x, y) = (t.x, fy(t.y + t.dy));
        o += &format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" stroke=\"#111\" stroke-width=\"{}\"/>", n2(x), n2(y), n2(t.dx), n2(t.dy), hex(t.part), n2(sw));
        let e = sides(t, &inp.opts.edges(&inp.parts[t.part]));
        let (x1, y1, i) = (x + t.dx, y + t.dy, sw * 2.5);
        for (on, l) in e.iter().zip([[x, y1 - i, x1, y1 - i], [x, y + i, x1, y + i], [x + i, y, x + i, y1], [x1 - i, y, x1 - i, y1]]) {
            if *on {
                o += &format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#c2410c\" stroke-width=\"{}\"/>", n2(l[0]), n2(l[1]), n2(l[2]), n2(l[3]), n2(sw * 5.0));
            }
        }
        let turn = t.dy > t.dx * 1.3;
        let (a, c) = if turn { (t.dy, t.dx) } else { (t.dx, t.dy) };
        let (name, sz) = (part_name(inp, t.part, pg.tr), size(if t.turned { t.dy } else { t.dx }, if t.turned { t.dx } else { t.dy }));
        let f = font_for(&name, a * 0.88, c * 0.36, big / 45.0);
        let g = font_for(&sz, a * 0.88, c * 0.3, big / 55.0);
        let (cx, cy, d) = (x + t.dx / 2.0, y + t.dy / 2.0, f * 0.6);
        o += &text(if turn { cx - d } else { cx }, if turn { cy } else { cy - d }, f, turn, true, &name);
        o += &text(if turn { cx + g * 0.75 } else { cx }, if turn { cy } else { cy + g * 0.75 }, g, turn, false, &sz);
    }
    // Nummern an den Schnitten, gleich gezählt wie in der Liste darunter
    let r = big / 95.0;
    let mut k = 0;
    for (i, (c, n)) in cut_steps(&s.cuts).iter().enumerate() {
        let first = &s.cuts[k];
        k += *n as usize;
        let (x, y) = if c.along { (first.a[0] + r * 1.3, fy(first.a[1])) } else { (first.a[0], fy(first.a[1]) - r * 1.3) };
        o += &format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#111\"/><text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"#fff\">{}</text>", n2(x), n2(y), n2(r), n2(x), n2(y), n2(r * if i < 9 { 1.4 } else { 1.05 }), i + 1);
    }
    o + "</svg>"
}

/// kleines Bild eines Teils mit seinen Kanten und dem Pfeil der Maserung (20 × 14)
fn part_icon(edges: &[bool; 4], grain: Grain) -> String {
    let mut o = String::from("<svg class=\"pi\" viewBox=\"0 0 20 14\"><rect x=\"1.5\" y=\"1.5\" width=\"17\" height=\"11\" fill=\"#fff\" stroke=\"#888\" stroke-width=\".6\"/>");
    for (on, l) in edges.iter().zip(["M1.5 12.5H18.5", "M1.5 1.5H18.5", "M1.5 1.5V12.5", "M18.5 1.5V12.5"]) {
        if *on {
            o += &format!("<path d=\"{l}\" stroke=\"#c2410c\" stroke-width=\"2\"/>");
        }
    }
    o += match grain {
        Grain::Any => "",
        Grain::Along => "<path d=\"M5 7H15M12.8 5.2L15 7L12.8 8.8M7.2 5.2L5 7L7.2 8.8\" fill=\"none\" stroke=\"#333\" stroke-width=\".8\"/>",
        Grain::Across => "<path d=\"M10 3.6V10.4M8.2 5.4L10 3.6L11.8 5.4M8.2 8.6L10 10.4L11.8 8.6\" fill=\"none\" stroke=\"#333\" stroke-width=\".8\"/>",
    };
    o + "</svg>"
}

const CSS: &str = r#"
@page{size:A4;margin:12mm;}
body{background:#fff;color:#111;font:12px/1.4 -apple-system,"Segoe UI",Roboto,Arial,sans-serif;max-width:190mm;margin:0 auto;padding:4mm;-webkit-print-color-adjust:exact;print-color-adjust:exact;}
h1{font-size:20px;margin:0;}h2{font-size:14px;margin:14px 0 4px;border-bottom:1px solid #999;}.sub{color:#555;margin:4px 0 6px;}
table{border-collapse:collapse;width:100%;}th,td{border:1px solid #bbb;padding:2px 6px;text-align:left;font-weight:normal;}th{background:#eee;}
td.r,th.r{text-align:right;}.warn{color:#b00;font-weight:bold;}.facts{width:auto;}
.sheet{break-inside:avoid;page-break-inside:avoid;}.sheet>svg{display:block;width:100%;height:auto;max-height:150mm;}
ol.cuts{columns:3;margin:6px 0;padding-left:22px;}ol.cuts li{break-inside:avoid;}.pi{width:20px;height:14px;vertical-align:-2px;}
.key{display:inline-block;width:10px;height:10px;border:1px solid #555;vertical-align:-1px;margin-right:4px;}
@media print{body{padding:0 1px;}}
"#;

/// „Platte 2 · Birke 18 mm · “: der Name nur, wenn es einen gibt
pub fn sheet_title(inp: &Input, s: &Sheet, tr: Tr) -> String {
    let (kind, name) = (tr("pnl.board"), board_name(inp, s.board, tr));
    let name = if name == kind { String::new() } else { format!("{name} · ") };
    format!("{kind} {} · {name}", numbers(s))
}

/// der Plan als ganze HTML-Datei
pub fn plan_page(inp: &Input, p: &Plan, pg: &Page) -> String {
    let t = |k: &str| esc(&(pg.tr)(k));
    let size = |a: f64, c: f64| format!("{} × {}", (pg.len)(a), (pg.len)(c));
    let mut o = format!("<h1>{}</h1><p class=\"sub\">{}{}</p><table class=\"facts\">", esc(pg.title), if named(pg) { format!("{} · ", t("pnl.title")) } else { String::new() }, esc(pg.date));
    for (k, v) in pg.facts {
        o += &format!("<tr><th>{}</th><td>{}</td></tr>", esc(k), esc(v));
    }
    o += "</table>";
    if !p.missing.is_empty() {
        let l: Vec<String> = p.missing.iter().map(|(i, n)| format!("{n} × {}", part_name(inp, *i, pg.tr))).collect();
        o += &format!("<p class=\"warn\">{} {}</p>", t("pnl.missing"), esc(&l.join(", ")));
    }
    let band = inp.parts.iter().any(|q| inp.opts.edges(q).contains(&true));
    o += &format!("<h2>{} ({})</h2><table><tr><th>#</th><th>{}</th><th class=\"r\">{}</th><th class=\"r\">{}</th><th class=\"r\">{}</th><th>{}</th></tr>", t("pnl.parts"), esc(pg.unit), t("pnl.name"), t("pnl.done"), t("pnl.cut"), t("pnl.n"), t(if band { "pnl.edges" } else if inp.opts.shear() { "pnl.roll" } else { "pnl.grain" }));
    for (i, q) in inp.parts.iter().enumerate().filter(|(_, q)| q.n > 0) {
        let [a, c] = inp.opts.cut_size(q);
        o += &format!(
            "<tr><td><span class=\"key\" style=\"background:{}\"></span>{}</td><td>{}</td><td class=\"r\">{}</td><td class=\"r\"><b>{}</b></td><td class=\"r\">{}</td><td>{}</td></tr>",
            hex(i),
            i + 1,
            esc(&part_name(inp, i, pg.tr)),
            size(q.l, q.w),
            size(a, c),
            q.n,
            part_icon(&inp.opts.edges(q), q.grain)
        );
    }
    o += "</table>";
    if inp.opts.through() {
        let rim = inp.opts.edge();
        let first = if rim > 0.0 { t("pnl.trimFirst").replace("{m}", &format!("{} {}", (pg.len)(rim), esc(pg.unit))) + " " } else { String::new() };
        o += &format!("<p class=\"sub\">{first}{}</p>", t(if inp.opts.shear() { "pnl.shearNote" } else { "pnl.cutNote" }));
    }
    for s in &p.sheets {
        let b = &inp.boards[s.board];
        o += &format!("<div class=\"sheet\"><h2>{}{}{}</h2>{}", esc(&sheet_title(inp, s, pg.tr)), size(b.l, b.w), if s.n > 1 { format!(" · {} ×", s.n) } else { String::new() }, sheet_svg(inp, s, pg));
        if !s.cuts.is_empty() {
            o += "<ol class=\"cuts\">";
            for (c, n) in cut_steps(&s.cuts) {
                o += &format!("<li>{} <b>{}</b>{}</li>", t(if c.along { "pnl.cutAlong" } else { "pnl.cutAcross" }), (pg.len)(c.at), if n > 1 { format!(" · {n} ×") } else { String::new() });
            }
            o += "</ol>";
        }
        o += "</div>";
    }
    document(&o, pg.title, CSS)
}

/// hat das Projekt einen eigenen Namen?
fn named(pg: &Page) -> bool {
    pg.title != (pg.tr)("pnl.title")
}

fn document(body: &str, title: &str, css: &str) -> String {
    format!("<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>{css}</style></head><body>{body}</body></html>", esc(title))
}

// ------------------------------------------------------------------ Etiketten

/// Bogen mit Etiketten, alles in mm
pub struct Label {
    pub key: &'static str,
    page: (&'static str, f64, f64),
    pub cols: u32,
    pub rows: u32,
    pub w: f64,
    pub h: f64,
    left: f64,
    top: f64,
    gap: f64,
}
const A4: (&str, f64, f64) = ("A4", 210.0, 297.0);
const LETTER: (&str, f64, f64) = ("letter", 215.9, 279.4);
/// gängige Bögen; der erste ist normales Papier mit Schnittlinien
pub const LABELS: [Label; 6] = [
    Label { key: "paper", page: A4, cols: 2, rows: 6, w: 90.0, h: 45.0, left: 15.0, top: 13.5, gap: 0.0 },
    Label { key: "70x37", page: A4, cols: 3, rows: 8, w: 70.0, h: 37.0, left: 0.0, top: 0.5, gap: 0.0 },
    Label { key: "63x38", page: A4, cols: 3, rows: 7, w: 63.5, h: 38.1, left: 7.25, top: 15.15, gap: 2.5 },
    Label { key: "105x57", page: A4, cols: 2, rows: 5, w: 105.0, h: 57.0, left: 0.0, top: 6.0, gap: 0.0 },
    Label { key: "us5160", page: LETTER, cols: 3, rows: 10, w: 66.675, h: 25.4, left: 4.7625, top: 12.7, gap: 3.175 },
    Label { key: "us5163", page: LETTER, cols: 2, rows: 5, w: 101.6, h: 50.8, left: 3.96875, top: 12.7, gap: 4.7625 },
];

/// Etiketten für alle Teile des Plans, Platte für Platte. `skip` = so viele Felder des ersten Bogens sind schon weg
pub fn label_page(inp: &Input, p: &Plan, pg: &Page, form: &Label, skip: u32) -> String {
    let t = |k: &str| esc(&(pg.tr)(k));
    let size = |a: f64, c: f64| format!("{} × {}", (pg.len)(a), (pg.len)(c));
    let per = form.cols * form.rows;
    let mut count = vec![0u32; inp.parts.len()];
    let mut cells: Vec<String> = vec![String::new(); (skip % per) as usize];
    // Schrift passend zur Höhe des Etiketts
    let f = (form.h * 0.12).min(form.w * 0.07);
    for s in &p.sheets {
        for no in s.no..s.no + s.n {
            for i in &s.items {
                let q = &inp.parts[i.part];
                count[i.part] += 1;
                let cut = inp.opts.cut_size(q);
                let cut = if cut == [q.l, q.w] { String::new() } else { format!("<div class=\"s\">{} {}</div>", t("pnl.cut"), size(cut[0], cut[1])) };
                cells.push(format!(
                    "<div class=\"n\">{}</div><div class=\"d\">{} {}</div>{cut}<div class=\"f\"><span>{} {no} · {}/{}</span><span>{}</span></div>{}",
                    esc(&part_name(inp, i.part, pg.tr)),
                    size(q.l, q.w),
                    esc(pg.unit),
                    t("pnl.board"),
                    count[i.part],
                    q.n,
                    if named(pg) { esc(pg.title) } else { String::new() },
                    part_icon(&inp.opts.edges(q), q.grain)
                ));
            }
        }
    }
    let (page, pw, ph) = form.page;
    let mut o = String::new();
    for l in cells.chunks(per as usize) {
        o += "<div class=\"page\">";
        for (k, c) in l.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
            let (x, y) = (k as u32 % form.cols, k as u32 / form.cols);
            o += &format!("<div class=\"l\" style=\"left:{}mm;top:{}mm\">{c}</div>", n2(form.left + f64::from(x) * (form.w + form.gap)), n2(form.top + f64::from(y) * form.h));
        }
        o += "</div>";
    }
    let css = format!(
        "@page{{size:{page};margin:0;}}body{{margin:0;color:#111;font:{f}mm/1.25 -apple-system,\"Segoe UI\",Roboto,Arial,sans-serif;-webkit-print-color-adjust:exact;print-color-adjust:exact;}}\
         .page{{position:relative;width:{pw}mm;height:{ph}mm;overflow:hidden;break-after:page;page-break-after:always;}}.page:last-child{{break-after:auto;page-break-after:auto;}}\
         .l{{position:absolute;box-sizing:border-box;width:{w}mm;height:{h}mm;padding:{pad}mm {side}mm;overflow:hidden;{border}}}\
         .n{{font-size:{big}mm;font-weight:bold;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;padding-right:{icon}mm;}}.d{{font-size:{big}mm;}}.s{{color:#333;}}\
         .f{{position:absolute;left:{side}mm;right:{side}mm;bottom:{pad}mm;display:flex;justify-content:space-between;gap:2mm;color:#333;white-space:nowrap;overflow:hidden;}}\
         .pi{{position:absolute;right:{side}mm;top:{pad}mm;width:{icon}mm;}}",
        f = n2(f),
        w = n2(form.w),
        h = n2(form.h),
        pad = n2(form.h * 0.09),
        side = n2(form.w * 0.05),
        big = n2(f * 1.35),
        icon = n2(form.h * 0.42),
        border = if form.key == "paper" { "border:.2mm dashed #888;" } else { "" }
    );
    document(&o, pg.title, &css)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panelplan::{plan, Board, Opts, Part, Tool};

    fn sample() -> (Input, Plan) {
        let inp = Input {
            parts: vec![
                Part { name: "Side <b>".into(), l: 720.0, w: 560.0, n: 5, grain: Grain::Along, edges: [true, false, false, true] },
                Part { name: String::new(), l: 300.0, w: 200.0, n: 2, ..Part::default() },
            ],
            boards: vec![Board { name: "Ply & \"co\"".into(), ..Board::default() }],
            opts: Opts { tool: Tool::Saw, ..Opts::default() },
        };
        let p = plan(&inp).unwrap();
        (inp, p)
    }
    fn page<'a>(facts: &'a [(String, String)]) -> Page<'a> {
        Page { title: "<script>alert(1)</script>", date: "today", facts, tr: &|k| format!("[{k}]"), len: &|v| format!("{v:.0}"), unit: "mm" }
    }

    #[test]
    fn the_plan_shows_every_part_and_foreign_text_is_escaped() {
        let (inp, p) = sample();
        let facts = [("A<".to_string(), "1 & 2".to_string())];
        let h = plan_page(&inp, &p, &page(&facts));
        assert!(!h.contains("<script") && !h.contains("<b>\"") && h.contains("Side &lt;b&gt;") && h.contains("Ply &amp; &quot;co&quot;") && h.contains("A&lt;"), "{h}");
        let shown: usize = p.sheets.iter().map(|s| sheet_svg(&inp, s, &page(&[])).matches("Side &lt;b&gt;</text>").count()).sum();
        assert_eq!(shown, p.sheets.iter().map(|s| s.items.iter().filter(|i| i.part == 0).count()).sum::<usize>());
        // Zuschnitt = Fertigmaß ohne Band, zwei Kanten zu 1 mm
        assert!(h.contains("719 × 559") && h.contains("720 × 560") && h.contains("[pnl.part] 2"));
        // so viele Zeilen wie Schnitte in der Liste
        assert_eq!(h.matches("<li>").count(), p.sheets.iter().map(|s| cut_steps(&s.cuts).len()).sum::<usize>());
    }

    /// Blechschere: volles Maß, kein Kantenband auf Plan und Etikett, eigener Hinweis
    #[test]
    fn a_shear_plan_has_no_edge_banding() {
        let (mut inp, _) = sample();
        inp.opts.tool = Tool::Shear;
        let p = plan(&inp).unwrap();
        let h = plan_page(&inp, &p, &page(&[]));
        assert!(h.contains("[pnl.roll]") && h.contains("[pnl.shearNote]") && !h.contains("[pnl.trimFirst]") && !h.contains("[pnl.edges]"));
        for t in [h, label_page(&inp, &p, &page(&[]), &LABELS[0], 0)] {
            assert!(t.contains("720 × 560") && !t.contains("719 × 559") && !t.contains("#c2410c"));
        }
    }

    #[test]
    fn one_label_for_every_piece() {
        let (inp, p) = sample();
        for f in &LABELS {
            let h = label_page(&inp, &p, &page(&[]), f, 0);
            assert_eq!(h.matches("class=\"l\"").count(), 7, "{}", f.key);
            assert_eq!(h.matches("class=\"page\"").count(), 1);
            assert!(!h.contains("<script") && h.contains("5/5") && h.contains("2/2"));
            // der Bogen passt aufs Papier
            assert!(f.left + f64::from(f.cols) * f.w + f64::from(f.cols - 1) * f.gap <= f.page.1 + 0.01 && f.top + f64::from(f.rows) * f.h <= f.page.2 + 0.01, "{}", f.key);
        }
        // angefangener Bogen: die ersten Felder bleiben frei, der Rest rückt nach
        let h = label_page(&inp, &p, &page(&[]), &LABELS[1], 20);
        assert_eq!((h.matches("class=\"l\"").count(), h.matches("class=\"page\"").count()), (7, 2));
        assert!(h.contains("left:140mm;top:222.5mm") && !h.contains("left:0mm;top:0.5mm\"><div class=\"n\">Side &lt;b&gt;</div><div class=\"d\">720 × 560 mm</div><div class=\"s\">[pnl.cut] 719 × 559</div><div class=\"f\"><span>[pnl.board] 1 · 1/5"));
    }

    #[test]
    fn colours_are_light_and_differ() {
        for i in 0..40 {
            let [r, g, b] = color(i);
            assert!(f64::from(r) * 0.3 + f64::from(g) * 0.59 + f64::from(b) * 0.11 > 160.0, "{i}");
            assert_ne!(color(i), color(i + 1));
        }
        assert_eq!((n2(-0.001), n2(1.5), n2(2.0)), ("0".into(), "1.5".into(), "2".into()));
    }
}
