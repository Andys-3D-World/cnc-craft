// Erzeugt src-wasm/panels.rs aus den Abschnitten in src/ui/panelTpl.ts (PANELS_TS).
// Aufruf: node scripts/genPanelTpl.mjs   – danach `node scripts/buildWasm.mjs --strict` und `node --test tests/panelTplRust.test.ts`.
//
// Jede Funktion wird mit einem Merk-Text statt der Übersetzung aufgerufen. Wie der Merk-Text im Ergebnis maskiert
// ist, verrät die Art des Platzhalters: {T:key} <span data-i18n>, {tip:key}/{ph:key} Attribute, {h:key} wie
// escapeHtml, {a:key} wie escapeAttr, {e:key} dazu ', {t:key} roh. {s:name} sind fertige Teile aus dem Fenster.
import { writeFileSync } from "node:fs";
import { PANELS_TS } from "../src/ui/panelTpl.ts";

const A = "\u0001", B = "\u0002", C = "\u0003", SA = "\u0004", SB = "\u0005";
const RAW = `<&"'`;
const KIND = { [RAW]: "t", "&lt;&amp;\"'": "h", "&lt;&amp;&quot;'": "a", "&lt;&amp;&quot;&#39;": "e" };

function template(name, f) {
  const tr = k => `${A}${k}${B}${RAW}${C}`;
  const s = new Proxy({}, { get: (_, k) => `${SA}${String(k)}${SB}` });
  let o = f(tr, s);
  if (/[{}]/.test(o)) throw new Error(`${name}: { oder } im Text`);
  if (o.includes('"##')) throw new Error(`${name}: "## im Text`);
  o = o.replace(new RegExp(`<span data-i18n="([^"]+)">${A}\\1${B}&lt;&amp;"'${C}</span>`, "g"), "{T:$1}");
  o = o.replace(new RegExp(`data-i18n-tip="([^"]+)" data-tip="${A}\\1${B}&lt;&amp;&quot;'${C}"`, "g"), "{tip:$1}");
  o = o.replace(new RegExp(`data-i18n-ph="([^"]+)" placeholder="${A}\\1${B}&lt;&amp;&quot;'${C}"`, "g"), "{ph:$1}");
  o = o.replace(new RegExp(`${A}([^${B}]+)${B}([^${C}]*)${C}`, "g"), (_, k, p) => {
    if (!KIND[p]) throw new Error(`${name}: ${k} unbekannt maskiert`);
    return `{${KIND[p]}:${k}}`;
  });
  o = o.replace(new RegExp(`${SA}([^${SB}]+)${SB}`, "g"), "{s:$1}");
  if (/[\u0001-\u0005]/.test(o)) throw new Error(`${name}: Merk-Text übrig`);
  return o;
}

const list = Object.entries(PANELS_TS).map(([n, f]) => `    ("${n}", r##"${template(n, f)}"##),`).join("\n");

const rs = `//! KLEINE ABSCHNITTE DER RECHTEN SEITE (Spindel, Antasten, Laser-Ebenen, Plasma, Drehbank, Plotter, Rohteil, Orte …)
//! und die WERKZEUGLEISTEN (links, oben) als HTML – wie PANELS_TS in src/ui/panelTpl.ts bzw. toolbarTpl.ts bisher
//! (vorher direkt in den einzelnen src/ui/*Panel.ts, camPanel.ts, flyout.ts), Zeichen für Zeichen
//! (tests/panelTplRust.test.ts vergleicht beide).
//!
//! ERZEUGT von scripts/genPanelTpl.mjs aus src/ui/panelTpl.ts – nicht von Hand ändern, sondern dort und neu erzeugen.
//!
//! NUR DAS HTML: alle Knöpfe und Felder binden weiterhin die einzelnen Module über ihre ids. Platzhalter wie in
//! rightpanel.rs, dazu {h:key} (Text wie escapeHtml) und {a:key} (wie escapeAttr).

use crate::rightpanel;
use serde_json::{json, Map, Value};

/// (Name, Vorlage)
const PANELS: &[(&str, &str)] = &[
${list}
];

fn tpl(name: &str) -> Option<&'static str> {
    PANELS.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

/// Befehl "ui_panel": {name, keys: true} → {keys}; {name, tx, s} → {html}
pub fn run(a: &Value) -> Result<Value, String> {
    let name = a.get("name").and_then(|v| v.as_str()).ok_or("ui_panel: name")?;
    let tpl = tpl(name).ok_or("ui_panel: unbekannter Abschnitt")?;
    if a.get("keys").and_then(|v| v.as_bool()) == Some(true) {
        return Ok(json!({ "keys": rightpanel::keys_of(tpl) }));
    }
    let empty = Map::new();
    let tx = a.get("tx").and_then(|v| v.as_object()).unwrap_or(&empty);
    let s = a.get("s").and_then(|v| v.as_object()).unwrap_or(&empty);
    Ok(json!({ "html": rightpanel::expand("ui_panel", tpl, tx, s)? }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_build_and_stop_buttons_are_there() {
        for (name, _) in PANELS {
            let mut s = Map::new();
            for k in ["ovMin", "ovMax", "xyProbe", "tcSettings", "fly.shapes", "fly.curves", "fly.measure", "matOpts"] {
                s.insert(k.into(), json!(""));
            }
            let h = run(&json!({ "name": name, "tx": {}, "s": s })).unwrap();
            assert!(!h["html"].as_str().unwrap().contains('{'), "{name}");
        }
        assert!(tpl("spindlePanel").unwrap().contains(r#"<button id="sp-off" class="btn-secondary sp-stop""#));
        assert!(tpl("plotterSettings").unwrap().contains(r#"id="plt-send-stop""#));
        assert!(run(&json!({ "name": "nope", "keys": true })).is_err());
        assert!(run(&json!({ "name": "spindlePanel", "tx": {} })).is_err());
    }
}
`;
writeFileSync(new URL("../src-wasm/panels.rs", import.meta.url), rs);
console.log(`panels.rs: ${Object.keys(PANELS_TS).length} Abschnitte`);
