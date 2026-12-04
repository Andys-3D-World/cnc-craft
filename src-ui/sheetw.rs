//! EINRICHTEBLATT ALS RUST-OBERFLÄCHE (Schalter „Rust“). `sheet_html` ist der Zwilling von `sheetHtml` in
//! `src/setupSheet.ts` (gleiche Zeichen, alle Namen maskiert) – dieselbe Seite geht auch in die gespeicherte Datei.
//! `mount_setup_sheet` zeichnet die Leiste und die Seite in `#setup-sheet-overlay` (direkt unter body, sonst druckt
//! @media print sie nicht). Drucken, Speichern und Schließen bleiben im Fenster (Knöpfe über ihre Kennung).
use crate::dlg::{self, Texts};
use crate::jsmath::{js_num, to_fixed};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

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
struct Data {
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

/// wie esc() in setupSheet.ts
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn num(v: Option<f64>, dec: usize) -> String {
    v.map(|v| if v.is_finite() && v.abs() >= 1e21 { js_num(v) } else { to_fixed(v, dec) }).unwrap_or_else(|| "–".into())
}

fn html(d: &Data, tx: &Texts) -> String {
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

/// Seite des Einrichteblatts (Zwilling von sheetHtml). data: SheetData, texts: sheet.* (übersetzt)
#[wasm_bindgen]
pub fn sheet_html(data: &str, texts: &str) -> Result<String, JsValue> {
    let d: Data = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let tx = Texts::parse(texts)?;
    Ok(html(&d, &tx))
}

/// Leiste und Seite in `el` (#setup-sheet-overlay) zeichnen. bar: [drucken, speichern, schließen] (übersetzt),
/// css: SHEET_CSS, body: die Seite (aus sheet_html)
#[wasm_bindgen]
pub fn mount_setup_sheet(el: web_sys::HtmlElement, bar: Vec<String>, css: String, body: String) {
    let get = |i: usize| bar.get(i).cloned().unwrap_or_default();
    let (print, save, close) = (get(0), get(1), get(2));
    dlg::mount_page(el, move || {
        view! {
            <style>{css}</style>
            <div class="sheet-bar">
                <button type="button" class="btn-primary" id="sheet-print">"🖨 "{print}</button>
                <button type="button" class="btn-secondary" id="sheet-save">"💾 "{save}</button>
                <button type="button" class="btn-secondary" id="sheet-close">{close}</button>
            </div>
            <div class="setup-sheet" inner_html=body></div>
        }
    });
}
