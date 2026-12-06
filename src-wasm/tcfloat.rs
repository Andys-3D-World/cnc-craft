//! WERKZEUGWECHSEL-FENSTER (schwebt unten rechts) als HTML – wie tcFloatHtmlTs in src/ui/toolChangeHtml.ts bisher
//! (vorher render() in src/ui/toolChangeDialog.ts), Zeichen für Zeichen (tests/tcFloatRust.test.ts vergleicht beide).
//!
//! WICHTIG: Bis auf „Abgebrochen“ hat jeder Schritt den Stopp-Knopf (tc-b-stop). Die Knöpfe bindet weiterhin
//! toolChangeDialog.ts über ihre ids; den Ablauf selbst steuert toolChange.ts. Die Texte kommen fertig übersetzt
//! (mit Zahlen) aus dem Fenster; Knopf-Beschriftungen gehen wie bisher unverändert hinein, alles andere maskiert.

use crate::rightpanel::esc_attr as esc;
use serde_json::{json, Value};

/// Schritte, in denen die Maschine selbst fährt (Anzeige „läuft“)
const BUSY: [&str; 6] = ["atc", "parking", "measureRef", "travel", "probing", "returning"];

fn btn(id: &str, label: &str, cls: &str) -> String {
    format!(r#"<button id="{id}" class="{cls}">{label}</button>"#)
}

pub fn html(v: &Value) -> Result<String, String> {
    let st = v.get("st").and_then(|x| x.as_str()).ok_or("tc_float: st")?;
    let flag = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    let tx = v.get("tx").ok_or("tc_float: tx")?;
    let x = |k: &str| -> Result<&str, String> { tx.get(k).and_then(|x| x.as_str()).ok_or_else(|| format!("tc_float: tx.{k}")) };
    let sec = "btn-secondary";
    let pri = "btn-primary";
    let stop = btn("tc-b-stop", &format!("⏹ {}", x("stop")?), "btn-secondary dlg-danger");
    let buttons = match st {
        "manual" => {
            let plate = if flag("grbl") {
                btn("tc-b-plate", &format!("⊥ {}", x("plateNow")?), sec)
            } else {
                String::new()
            };
            plate + &btn("tc-b-mresume", &format!("▶ {}", x("resume")?), pri) + &stop
        }
        "waitSwap" => btn("tc-b-go", &format!("📏 {}", x("measure")?), pri) + &btn("tc-b-skip", x("skip")?, sec) + &stop,
        "waitPlate" => btn("tc-b-go", &format!("⊥ {}", x("probe")?), pri) + &btn("tc-b-skip", x("skip")?, sec) + &stop,
        "failed" => btn("tc-b-go", &format!("↻ {}", x("retry")?), pri) + &btn("tc-b-skip", x("skip")?, sec) + &stop,
        "waitRemove" => btn("tc-b-go", &format!("✓ {}", x("removed")?), pri) + &stop,
        "waitResume" => btn("tc-b-go", &format!("▶ {}", x("resume")?), pri) + &stop,
        "atcStep" => btn("tc-b-go", &format!("▶ {}", x("magStep")?), pri) + &stop,
        "aborted" => btn("tc-b-close", x("close")?, sec),
        _ => stop,
    };
    let extra = match st {
        "waitResume" => {
            let res = if flag("delta") {
                format!(r#"<div class="tc-result">{}</div>"#, esc(x("resDelta")?))
            } else if flag("zSet") {
                format!(r#"<div class="tc-result">{}</div>"#, esc(x("resPlate")?))
            } else {
                String::new()
            };
            let sp = if flag("spindle") {
                format!(r#"<div class="dlg-hint">{}</div>"#, esc(x("resSpindle")?))
            } else {
                String::new()
            };
            res + &sp
        }
        "atcStep" => format!(
            r#"<div class="tc-result">{}</div><div class="dlg-hint">{}</div>"#,
            esc(x("stepText")?),
            esc(x("stepHint")?)
        ),
        _ => String::new(),
    };
    let msg = v.get("msg").and_then(|x| x.as_str()).unwrap_or("");
    let msg = if msg.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="tc-msg">⚠ {}</div>"#, esc(msg))
    };
    let live = if matches!(st, "waitPlate" | "waitSwap" | "failed") {
        r#"<div class="pr-live" id="tc-live"></div>"#
    } else {
        ""
    };
    let busy = if BUSY.contains(&st) { " tc-busy" } else { "" };
    Ok(format!(
        "\n    <h3>{} {}</h3>\n    <div class=\"tc-tool\">{}</div>\n    <div class=\"tc-step{busy}\">{}</div>\n    {msg}\n    {extra}\n    {live}\n    <div class=\"dlg-buttons tc-buttons\">{buttons}</div>",
        if flag("drift") { "🌡" } else { "🔧" },
        esc(x("title")?),
        esc(x("tool")?),
        esc(x("step")?),
    ))
}

/// Befehl "tc_float": TcView → {html}
pub fn run(a: &Value) -> Result<Value, String> {
    Ok(json!({ "html": html(a)? }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(st: &str) -> Value {
        let keys = [
            "title",
            "tool",
            "step",
            "resDelta",
            "resPlate",
            "resSpindle",
            "stepText",
            "stepHint",
            "stop",
            "plateNow",
            "resume",
            "measure",
            "skip",
            "probe",
            "retry",
            "removed",
            "magStep",
            "close",
        ];
        let tx: serde_json::Map<String, Value> = keys.iter().map(|k| (k.to_string(), json!(k))).collect();
        json!({ "st": st, "drift": false, "grbl": true, "delta": false, "zSet": false, "spindle": false, "msg": "", "tx": tx })
    }

    #[test]
    fn stop_is_there_except_when_aborted() {
        for st in [
            "manual",
            "parking",
            "measureRef",
            "travel",
            "waitSwap",
            "waitPlate",
            "probing",
            "failed",
            "waitRemove",
            "atc",
            "atcStep",
            "returning",
            "waitResume",
            "x",
        ] {
            assert!(
                html(&view(st))
                    .unwrap()
                    .contains(r#"<button id="tc-b-stop" class="btn-secondary dlg-danger">⏹ stop</button>"#),
                "{st}"
            );
        }
        let h = html(&view("aborted")).unwrap();
        assert!(!h.contains("tc-b-stop") && h.contains("tc-b-close"));
    }
}
