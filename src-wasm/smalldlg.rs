//! KLEINE FENSTER UND LISTEN als HTML – wie die *Ts-Fassungen in src/ui/smallDlgHtml.ts bisher (vorher direkt in
//! src/editor/shapeLibrary.ts, src/editor/testCardRead.ts und src/camera/camera.ts), Zeichen für Zeichen
//! (tests/smallDlgRust.test.ts vergleicht beide).
//!
//! Befehle: sl_dlg, sl_grid (Formen-Bibliothek), tc_dlg, tc_help, tc_table, tc_div (Testkarte ablesen),
//! cam_src (Kamera-Quellen). NUR DAS HTML: Klicks, Speichern und Einfügen bleiben im Fenster.
//! Texte der Formen-Bibliothek kommen wie bei t() roh (eigene Sprachpakete laufen vorher durch safeText),
//! Testkarte maskiert alles wie esc() dort (5 Zeichen), Kamera wie esc() dort (4 Zeichen).

use crate::jsmath::{self, js_num};
use crate::rightpanel::{esc5, esc_attr};
use serde_json::{json, Map, Value};

fn tx<'a>(a: &'a Value, cmd: &str) -> Result<&'a Map<String, Value>, String> {
    a.get("tx")
        .and_then(|v| v.as_object())
        .ok_or_else(|| format!("{cmd}: tx"))
}

fn text(tx: &Map<String, Value>, k: &str) -> String {
    tx.get(k).and_then(|v| v.as_str()).unwrap_or(k).to_string()
}

fn num(a: &Value, k: &str, cmd: &str) -> Result<f64, String> {
    a.get(k)
        .and_then(|v| v.as_f64())
        .ok_or_else(|| format!("{cmd}: {k}"))
}

fn s<'a>(a: &'a Value, k: &str, cmd: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{cmd}: {k}"))
}

fn list<'a>(a: &'a Value, k: &str, cmd: &str) -> Result<&'a Vec<Value>, String> {
    a.get(k)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{cmd}: {k}"))
}

fn html(h: String) -> Value {
    json!({ "html": h })
}

/// Befehl "sl_dlg": {size, cats, tx} → Rahmen der Formen-Bibliothek
pub fn sl_dlg(a: &Value) -> Result<Value, String> {
    const C: &str = "sl_dlg";
    let tx = tx(a, C)?;
    let size = num(a, "size", C)?;
    let mut cats = String::new();
    for c in list(a, "cats", C)? {
        let c = c.as_str().ok_or("sl_dlg: cats")?;
        cats.push_str(&format!(
            r#"<button type="button" class="sl-cat" data-cat="{c}">{}</button>"#,
            text(tx, &format!("sl.cat.{c}"))
        ));
    }
    Ok(html(format!(
        r#"
    <div class="dlg-box" role="dialog" style="width:560px;">
      <h3>🔷 {}</h3>
      <div class="sl-cats">{cats}</div>
      <div class="sl-grid" id="sl-grid"></div>
      <label class="prop-row">{}<input type="number" id="sl-size" min="1" step="1" class="prop-input" value="{}"></label>
      <div class="dlg-hint">{}</div>
      <div class="dlg-buttons"><button id="sl-close" class="btn-secondary" style="margin-left:auto;">{}</button></div>
    </div>"#,
        text(tx, "sl.title"),
        text(tx, "sl.size"),
        jsmath::js_num(size),
        text(tx, "sl.hint"),
        text(tx, "dlg.close")
    )))
}

/// Befehl "sl_grid": {items: [{id, name, svg}]} → Knöpfe des Rasters (Bild kommt fertig aus dem Fenster)
pub fn sl_grid(a: &Value) -> Result<Value, String> {
    const C: &str = "sl_grid";
    let mut o = String::new();
    for it in list(a, "items", C)? {
        let (id, name, svg) = (s(it, "id", C)?, s(it, "name", C)?, s(it, "svg", C)?);
        o.push_str(&format!(
            r#"<button type="button" class="sl-item" data-id="{id}" title="{name}">{svg}<span>{name}</span></button>"#
        ));
    }
    Ok(html(o))
}

fn help(tx: &Map<String, Value>) -> String {
    let mut o = String::from(r#"<ul class="tc-help-list">"#);
    for i in 1..=6 {
        o.push_str(&format!(
            "<li>{}</li>",
            esc5(&text(tx, &format!("tcard.help.{i}")))
        ));
    }
    o.push_str("</ul>");
    o
}

/// Befehl "tc_help": {tx} → kurze Hilfe der Testkarte (auch im Generator)
pub fn tc_help(a: &Value) -> Result<Value, String> {
    Ok(html(help(tx(a, "tc_help")?)))
}

/// Befehl "tc_dlg": {material, thickness, tx} → Rahmen „Testkarte ablesen“
pub fn tc_dlg(a: &Value) -> Result<Value, String> {
    const C: &str = "tc_dlg";
    let tx = tx(a, C)?;
    let e = |k: &str| esc5(&text(tx, k));
    Ok(html(format!(
        r#"
    <div class="dlg-box" role="dialog" style="width:680px;">
      <h3>🔍 {}</h3>
      <div class="dlg-hint">{}</div>
      <label class="dlg-row"><span>{}</span><input id="tcr-material" type="text" maxlength="60" value="{}" style="width:200px;"></label>
      <label class="dlg-row"><span>{}</span><span class="dlg-num"><input id="tcr-thickness" type="number" step="0.5" min="0" value="{}"><em>mm</em></span></label>
      <div id="tcr-body"></div>
      <details class="tc-help"><summary>{}</summary>{}</details>
      <div class="dlg-buttons"><button id="tcr-close" class="btn-primary">{}</button></div>
    </div>"#,
        e("tcard.readTitle"),
        e("tcard.readDesc"),
        e("tcard.material"),
        esc5(s(a, "material", C)?),
        e("tcard.thickness"),
        jsmath::js_num(num(a, "thickness", C)?),
        e("tcard.helpTitle"),
        help(tx),
        e("tcard.close")
    )))
}

/// Befehl "tc_table": {kind: "grid" | "interval" | "kerf" | "scan", cells: [{r, c, power, speed, interval, v, scanMm}]}
/// → Zeilen der Auswahl-Tabelle. Aufschrift, Zeilenkopf und Tönung je Art (wie bisher in testCardRead.ts): Raster =
/// Leistung, Kopf Geschwindigkeit, Tönung nach Leistung; Linienabstand = v (sonst interval); Schnittbreite = v;
/// Versatz = scanMm, Kopf Geschwindigkeit. Zeilen in der Reihenfolge ihres ersten Feldes, Kopf vom ersten Feld der Zeile
pub fn tc_table(a: &Value) -> Result<Value, String> {
    const C: &str = "tc_table";
    struct Cell {
        r: f64,
        c: f64,
        text: String,
        head: String,
        tint: f64,
    }
    let kind = s(a, "kind", C)?;
    let opt = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_f64());
    let mut cells = Vec::new();
    for v in list(a, "cells", C)? {
        let (text, head, tint) = match kind {
            "grid" => {
                let p = num(v, "power", C)?;
                (
                    js_num(p),
                    js_num(num(v, "speed", C)?),
                    0.1 + 0.8 * p / 100.0,
                )
            }
            "interval" => (
                js_num(opt(v, "v").map_or_else(|| num(v, "interval", C), Ok)?),
                String::new(),
                0.45,
            ),
            "kerf" => (js_num(num(v, "v", C)?), String::new(), 0.3),
            "scan" => (
                js_num(num(v, "scanMm", C)?),
                js_num(num(v, "speed", C)?),
                0.3,
            ),
            _ => return Err("tc_table: kind".into()),
        };
        cells.push(Cell {
            r: num(v, "r", C)?,
            c: num(v, "c", C)?,
            text,
            head,
            tint,
        });
    }
    let mut rows: Vec<f64> = Vec::new();
    for c in &cells {
        if !rows.contains(&c.r) {
            rows.push(c.r);
        }
    }
    let mut o = String::new();
    for r in rows {
        let in_row: Vec<&Cell> = cells.iter().filter(|c| c.r == r).collect();
        o.push_str(r#"<div class="tc-row">"#);
        let head = &in_row[0].head;
        if !head.is_empty() {
            o.push_str(&format!(r#"<span class="tc-head">{}</span>"#, esc5(head)));
        }
        for c in in_row {
            o.push_str(&format!(
                r#"<button type="button" class="tc-cell" data-r="{}" data-c="{}" style="--a:{}">{}</button>"#,
                jsmath::js_num(c.r),
                jsmath::js_num(c.c),
                jsmath::to_fixed(c.tint, 2),
                esc5(&c.text)
            ));
        }
        o.push_str("</div>");
    }
    Ok(html(o))
}

/// Befehl "tc_div": {cls: "tc-sect" | "dlg-hint", text} → Abschnitts-Überschrift oder Hinweis
pub fn tc_div(a: &Value) -> Result<Value, String> {
    const C: &str = "tc_div";
    let cls = s(a, "cls", C)?;
    if cls != "tc-sect" && cls != "dlg-hint" {
        return Err("tc_div: cls".into());
    }
    Ok(html(format!(
        r#"<div class="{cls}">{}</div>"#,
        esc5(s(a, "text", C)?)
    )))
}

/// Befehl "cam_src": {cams: [{id, label}], tx} → Auswahl der Kamera-Quellen
pub fn cam_src(a: &Value) -> Result<Value, String> {
    const C: &str = "cam_src";
    let tx = tx(a, C)?;
    let mut o = format!(
        r#"<option value="">{}</option>"#,
        esc_attr(&text(tx, "cam.choose"))
    );
    for c in list(a, "cams", C)? {
        o.push_str(&format!(
            r#"<option value="dev:{}">🎥 {}</option>"#,
            esc_attr(s(c, "id", C)?),
            esc_attr(s(c, "label", C)?)
        ));
    }
    o.push_str(&format!(
        r#"<option value="ip">🌐 {}</option>"#,
        esc_attr(&text(tx, "cam.ipCam"))
    ));
    Ok(html(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_dialogs_build() {
        let h = sl_dlg(&json!({ "size": 50, "cats": ["basic"], "tx": {} })).unwrap();
        assert!(h["html"].as_str().unwrap().contains(r#"value="50""#));
        let h = tc_table(&json!({ "kind": "scan", "cells": [
            { "r": 0, "c": 0, "scanMm": 0.125, "speed": 1000 },
            { "r": 1, "c": 0, "scanMm": -0.0, "speed": 2000 },
            { "r": 0, "c": 1, "scanMm": 0.2, "speed": 1000 } ] }))
        .unwrap();
        assert_eq!(
            h["html"],
            concat!(
                r#"<div class="tc-row"><span class="tc-head">1000</span><button type="button" class="tc-cell" data-r="0" data-c="0" style="--a:0.30">0.125</button>"#,
                r#"<button type="button" class="tc-cell" data-r="0" data-c="1" style="--a:0.30">0.2</button></div>"#,
                r#"<div class="tc-row"><span class="tc-head">2000</span><button type="button" class="tc-cell" data-r="1" data-c="0" style="--a:0.30">0</button></div>"#
            )
        );
        let g = tc_table(
            &json!({ "kind": "grid", "cells": [{ "r": 0, "c": 0, "power": 50, "speed": 900 }] }),
        )
        .unwrap();
        assert!(g["html"]
            .as_str()
            .unwrap()
            .contains(r#"style="--a:0.50">50<"#));
        let i = tc_table(&json!({ "kind": "interval", "cells": [{ "r": 0, "c": 0, "interval": 0.1, "v": null }] })).unwrap();
        assert!(i["html"].as_str().unwrap().contains(">0.1<"));
        assert!(tc_table(&json!({ "kind": "x", "cells": [{ "r": 0, "c": 0 }] })).is_err());
        assert!(tc_div(&json!({ "cls": "x\"", "text": "" })).is_err());
        let h = cam_src(&json!({ "cams": [{ "id": "a\"b", "label": "it's" }], "tx": {} })).unwrap();
        assert!(h["html"]
            .as_str()
            .unwrap()
            .contains(r#"value="dev:a&quot;b">🎥 it's<"#));
        assert!(tc_dlg(&json!({ "material": "x", "tx": {} })).is_err());
    }
}
