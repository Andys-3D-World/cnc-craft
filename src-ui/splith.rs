//! GROSSES TEIL TEILEN: INHALT DES FENSTERS ALS HTML – vorher `bodyHtml` in src/ui/splitPanel.ts.
//!
//! Nur eigene Texte (übersetzt und maskiert) und feste Kennungen; das Fenster füllt und verdrahtet splitpw.rs / splitw.rs.
use crate::edcmd::jstr;
use wasm_bindgen::prelude::*;

/// wie `rowCss` / `checkCss` in src/ui/toolPanel.ts
const ROW_CSS: &str = "display:flex;justify-content:space-between;align-items:center;gap:10px;font-size:0.85rem;";
const CHECK_CSS: &str = "display:flex;gap:6px;align-items:center;font-size:0.85rem;";
/// wie `MAX_SEAMS` / `SEAM_JOINTS` in src/seamSplit.ts
const MAX_SEAMS: u32 = 12;
const SEAM_JOINTS: [&str; 3] = ["puzzle", "finger", "butt"];

/// & < > " ' maskieren (wie `esc` bisher)
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

fn num_row(label: &str, id: &str, attrs: &str) -> String {
    format!("<label style=\"{ROW_CSS}\">{label}<input type=\"number\" id=\"{id}\" class=\"prop-input\" style=\"width:84px;\" {attrs}></label>")
}

/// Inhalt des Fensters; kind = mill / laser / plasma, stored = Teilung schon gespeichert (Knopf „entfernen“), hint = Hinweis oben
pub(crate) fn body_html(t: impl Fn(&str) -> String, kind: &str, stored: bool, hint: &str) -> String {
    let mut o = String::new();
    o.push_str("\n      <div style=\"font-size:0.78rem;color:var(--text-muted);\">");
    o.push_str(&esc(hint));
    o.push_str("</div>\n      ");
    if kind == "laser" {
        o.push_str("<div style=\"font-size:0.78rem;display:flex;flex-direction:column;gap:4px;border:1px solid var(--border-color);border-radius:8px;padding:6px 8px;\">\n        <b style=\"font-size:0.82rem;\">");
        o.push_str(&esc(&t("seam.cutLayers")));
        o.push_str(
            "</b>\n        <div id=\"ss-cut\" style=\"display:flex;flex-wrap:wrap;gap:4px 12px;\"></div>\n        <span style=\"color:var(--text-muted);\">",
        );
        o.push_str(&esc(&t("seam.ruleLaser")));
        o.push_str(" <span id=\"ss-cut-auto\"></span></span>\n      </div>");
    } else if kind == "plasma" {
        o.push_str("<div style=\"font-size:0.78rem;color:var(--text-muted);border:1px solid var(--border-color);border-radius:8px;padding:6px 8px;\">");
        o.push_str(&esc(&t("seam.rulePlasma")));
        o.push_str("</div>");
    }
    o.push_str("\n      <div style=\"display:flex;gap:6px;align-items:center;font-size:0.85rem;flex-wrap:wrap;\">\n        <button type=\"button\" class=\"btn-secondary btn-compact\" data-act=\"fit\" title=\"");
    o.push_str(&esc(&t(if kind == "mill" { "seam.fitTip" } else { "seam.fitTipBeam" })));
    o.push_str("\">⤢ ");
    o.push_str(&esc(&t("seam.fit")));
    o.push_str("</button>\n        <input type=\"number\" id=\"ss-cols\" data-unit=\"none\" class=\"prop-input\" min=\"1\" max=\"");
    o.push_str(&(MAX_SEAMS + 1).to_string());
    o.push_str("\" step=\"1\" style=\"width:46px;\" title=\"");
    o.push_str(&esc(&t("seam.cols")));
    o.push_str("\">\n        ×\n        <input type=\"number\" id=\"ss-rows\" data-unit=\"none\" class=\"prop-input\" min=\"1\" max=\"");
    o.push_str(&(MAX_SEAMS + 1).to_string());
    o.push_str("\" step=\"1\" style=\"width:46px;\" title=\"");
    o.push_str(&esc(&t("seam.rows")));
    o.push_str("\">\n        <button type=\"button\" class=\"btn-secondary btn-compact\" data-act=\"even\" title=\"");
    o.push_str(&esc(&t("seam.evenTip")));
    o.push_str("\">");
    o.push_str(&esc(&t("seam.even")));
    o.push_str("</button>\n      </div>\n      <b style=\"font-size:0.85rem;\">");
    o.push_str(&esc(&t("seam.list")));
    o.push_str("</b>\n      <div id=\"ss-list\" style=\"display:flex;flex-direction:column;gap:3px;max-height:120px;overflow:auto;flex-shrink:0;\"></div>\n      <div style=\"display:flex;gap:6px;\">\n        <button type=\"button\" class=\"btn-secondary btn-compact\" data-act=\"addx\" style=\"flex:1;\">＋ ");
    o.push_str(&esc(&t("seam.addX")));
    o.push_str("</button>\n        <button type=\"button\" class=\"btn-secondary btn-compact\" data-act=\"addy\" style=\"flex:1;\">＋ ");
    o.push_str(&esc(&t("seam.addY")));
    o.push_str("</button>\n        <button type=\"button\" class=\"btn-secondary btn-compact\" data-act=\"del\" title=\"");
    o.push_str(&esc(&t("seam.del")));
    o.push_str("\">🗑</button>\n      </div>\n      <div id=\"ss-fields\" style=\"display:flex;flex-direction:column;gap:6px;\">\n        ");
    o.push_str(&num_row(&esc(&t("seam.pos")), "ss-pos", "data-unit=\"mm\" step=\"1\""));
    o.push_str("\n        <label style=\"");
    o.push_str(ROW_CSS);
    o.push_str("\">");
    o.push_str(&esc(&t("seam.joint")));
    o.push_str("\n          <select id=\"ss-joint\" class=\"prop-input\" style=\"width:170px;\">");
    for j in SEAM_JOINTS {
        o.push_str(&format!("<option value=\"{j}\">{}</option>", esc(&t(&format!("seam.joint.{j}")))));
    }
    o.push_str("</select></label>\n        <span id=\"ss-size-row\">");
    o.push_str(&num_row(&esc(&t("seam.sizeKnob")), "ss-size", "data-unit=\"mm\" min=\"1\" step=\"1\""));
    o.push_str("</span>\n        <span id=\"ss-fsize-row\">");
    o.push_str(&num_row(&esc(&t("seam.sizeFinger")), "ss-fsize", "data-unit=\"mm\" min=\"1\" step=\"1\""));
    o.push_str("</span>\n        <span id=\"ss-depth-row\">");
    o.push_str(&num_row(&esc(&t("seam.depth")), "ss-depth", "data-unit=\"mm\" min=\"0.5\" step=\"1\""));
    o.push_str("</span>\n        <span id=\"ss-count-row\">");
    o.push_str(&num_row(
        &esc(&t("seam.count")),
        "ss-count",
        "data-unit=\"none\" min=\"0\" max=\"200\" step=\"1\"",
    ));
    o.push_str("</span>\n        <span id=\"ss-spacing-row\">");
    o.push_str(&num_row(&esc(&t("seam.spacing")), "ss-spacing", "data-unit=\"mm\" min=\"2\" step=\"10\""));
    o.push_str("</span>\n        <span id=\"ss-clear-row\">");
    o.push_str(&num_row(
        &esc(&t("seam.clear")),
        "ss-clear",
        "data-unit=\"mm\" min=\"0\" max=\"5\" step=\"0.05\"",
    ));
    o.push_str("</span>\n        <label style=\"");
    o.push_str(CHECK_CSS);
    o.push_str("\" id=\"ss-alt-row\"><input type=\"checkbox\" id=\"ss-alt\"> ");
    o.push_str(&esc(&t("seam.alt")));
    o.push_str("</label>\n        <button type=\"button\" class=\"btn-secondary btn-compact\" data-act=\"all\">");
    o.push_str(&esc(&t("seam.toAll")));
    o.push_str(
        "</button>\n      </div>\n      <div id=\"ss-gap\" style=\"font-size:0.78rem;color:var(--text-muted);\"></div>\n      <b style=\"font-size:0.85rem;\">",
    );
    o.push_str(&esc(&t(if kind == "mill" { "seam.pieces" } else { "seam.piecesBeam" })));
    o.push_str("</b>\n      <div id=\"ss-pieces\" style=\"display:flex;flex-wrap:wrap;gap:4px;font-size:0.8rem;\"></div>\n      <div id=\"ss-issues\" style=\"font-size:0.78rem;display:flex;flex-direction:column;gap:3px;\"></div>\n      <div style=\"font-size:0.75rem;color:var(--text-muted);\">");
    o.push_str(&esc(&t(match kind {
        "laser" => "seam.testNoteLaser",
        "plasma" => "seam.testNotePlasma",
        _ => "seam.testNote",
    })));
    o.push_str("</div>\n      ");
    if stored {
        o.push_str("<button type=\"button\" class=\"btn-secondary btn-compact\" data-act=\"remove\">");
        o.push_str(&esc(&t("seam.remove")));
        o.push_str("</button>");
    }
    o
}

/// für den Vergleichstest: host.t wie in der App
#[wasm_bindgen]
pub fn split_body_html(host: JsValue, kind: String, stored: bool, hint: String) -> String {
    let t = |k: &str| jstr(&crate::gglue::mc(&host, "t", &[k.into()]).unwrap_or(JsValue::UNDEFINED));
    body_html(t, &kind, stored, &hint)
}
