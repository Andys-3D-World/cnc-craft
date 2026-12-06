//! GAMEPAD-ABSCHNITT (Reiter „Maschine“): Oberfläche und Live-Anzeige – wie die *Ts-Fassungen in src/ui/gamepadUi.ts
//! bisher (vorher direkt in src/ui/gamepadPanel.ts), Zeichen für Zeichen (tests/gamepadUiRust.test.ts vergleicht beide).
//!
//! NUR ANZEIGE: ob gefahren werden darf (Totmann, Sperrgründe), entscheiden gamepad.ts und jogrules.rs. Die Anzeige
//! läuft nur bei offenem Abschnitt; die Knöpfe und Felder bindet weiterhin gamepadPanel.ts über ihre ids.

use crate::jogrules::{button_label, SPEED_LEVELS};
use crate::jsmath;
use crate::rightpanel;
use serde_json::{json, Map, Value};

/// Vorlage – aus gamepadPanel.ts übernommen (Knopf-Listen ausgeschrieben), Platzhalter wie in rightpanel.rs
const TPL: &str = r#"
    <div class="menu-section-unified" id="gp-section">
      <h3 class="menu-trigger">{T:gp.title}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">{T:gp.intro}</div>
        <label class="prop-row" style="cursor:pointer;">{T:gp.enable}<input type="checkbox" id="gp-enabled" style="width:auto;"></label>
        <div id="gp-status" class="gp-status"></div>
        <div id="gp-name" class="tool-scope"></div>
        <div id="gp-live" style="display:none;">
          <div id="gp-buttons" class="gp-buttons"></div>
          <div id="gp-axes" class="gp-axes" style="margin-top:4px;"></div>
        </div>
        <div id="gp-nonstd" class="tool-scope" style="display:none;">{T:gp.nonStandard}</div>

        <div class="gp-head">{T:gp.moveHead}</div>
        <label class="prop-row" {tip:gp.deadmanTip}>{T:gp.deadman}<select class="gp-select" id="gp-deadman"><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label>
        <label class="prop-row" {tip:gp.maxFeedTip}>{T:gp.maxFeed}<input type="number" id="gp-maxfeed" class="prop-input" min="10" step="100"></label>
        <label class="prop-row" {tip:gp.maxFeedZTip}>{T:gp.maxFeedZ}<input type="number" id="gp-maxfeedz" class="prop-input" min="10" step="50"></label>
        <label class="prop-row" {tip:gp.deadzoneTip}>{T:gp.deadzone}<input type="number" id="gp-deadzone" class="prop-input" min="5" max="50" step="1"></label>
        <div id="gp-speed" class="tool-scope"></div>

        <div class="gp-head">{T:gp.buttonsHead}</div>
        <label class="prop-row">{T:gp.act.startPause}<select class="gp-select" data-gp-action="startPause"><option value="-1">—</option><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label><label class="prop-row">{T:gp.act.stop}<select class="gp-select" data-gp-action="stop"><option value="-1">—</option><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label><label class="prop-row">{T:gp.act.home}<select class="gp-select" data-gp-action="home"><option value="-1">—</option><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label><label class="prop-row">{T:gp.act.zeroXY}<select class="gp-select" data-gp-action="zeroXY"><option value="-1">—</option><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label><label class="prop-row">{T:gp.act.zeroZ}<select class="gp-select" data-gp-action="zeroZ"><option value="-1">—</option><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label><label class="prop-row">{T:gp.act.speedUp}<select class="gp-select" data-gp-action="speedUp"><option value="-1">—</option><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label><label class="prop-row">{T:gp.act.speedDown}<select class="gp-select" data-gp-action="speedDown"><option value="-1">—</option><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label><label class="prop-row">{T:gp.act.zUp}<select class="gp-select" data-gp-action="zUp"><option value="-1">—</option><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label><label class="prop-row">{T:gp.act.zDown}<select class="gp-select" data-gp-action="zDown"><option value="-1">—</option><option value="0">0 · A / ✕</option><option value="1">1 · B / ○</option><option value="2">2 · X / □</option><option value="3">3 · Y / △</option><option value="4">4 · LB / L1</option><option value="5">5 · RB / R1</option><option value="6">6 · LT / L2</option><option value="7">7 · RT / R2</option><option value="8">8 · Back / Share</option><option value="9">9 · Start / Options</option><option value="10">10 · LS / L3</option><option value="11">11 · RS / R3</option><option value="12">12 · ↑</option><option value="13">13 · ↓</option><option value="14">14 · ←</option><option value="15">15 · →</option><option value="16">16 · Home</option><option value="17">17</option><option value="18">18</option><option value="19">19</option></select></label>
        <div class="tool-scope">{T:gp.safety}</div>
      </div>
    </div>"#;

/// Math.round in JavaScript (auch -0 wie dort)
fn js_round(x: f64) -> f64 {
    let r = jsmath::js_round(x);
    if r == 0.0 && x.is_sign_negative() {
        -0.0
    } else {
        r
    }
}

/// Befehl "gp_panel": {keys: true} → {keys}; {tx} → {html}
pub fn panel(a: &Value) -> Result<Value, String> {
    if a.get("keys").and_then(|v| v.as_bool()) == Some(true) {
        return Ok(json!({ "keys": rightpanel::keys_of(TPL) }));
    }
    let empty = Map::new();
    let tx = a.get("tx").and_then(|v| v.as_object()).unwrap_or(&empty);
    Ok(json!({ "html": rightpanel::expand("gp_panel", TPL, tx, &empty)? }))
}

/// Befehl "gp_view": {v: GamepadView | null, enabled, deadman, maxFeed, maxFeedZ} → Zustandszeile, Tempo, Achsen-Balken
pub fn view(a: &Value) -> Result<Value, String> {
    let num = |k: &str| a.get(k).and_then(|v| v.as_f64()).ok_or_else(|| format!("gp_view: {k}"));
    let v = a.get("v").filter(|v| v.is_object());
    let pad = v.and_then(|v| v.get("pad")).filter(|p| p.is_object());
    let flag = |k: &str| v.and_then(|v| v.get(k)).and_then(|x| x.as_bool()).unwrap_or(false);
    let enabled = a.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
    let reason = v.and_then(|v| v.get("reason")).and_then(|x| x.as_str()).filter(|r| !r.is_empty());
    let (key, cls) = if v.is_some() && !flag("api") {
        ("gp.st.noApi".to_string(), "gp-status")
    } else if pad.is_none() {
        ("gp.st.noPad".into(), "gp-status")
    } else if !enabled {
        ("gp.st.off".into(), "gp-status")
    } else if let Some(r) = reason {
        (format!("gp.why.{r}"), "gp-status")
    } else if flag("driving") {
        ("gp.st.driving".into(), "gp-status gp-driving")
    } else {
        ("gp.st.ready".into(), "gp-status gp-ready")
    };
    let lv = v.and_then(|v| v.get("level")).and_then(|x| x.as_f64()).unwrap_or(1.0);
    if !(lv >= 0.0 && lv.fract() == 0.0 && (lv as usize) < SPEED_LEVELS.len()) {
        return Err("gp_view: level".into());
    }
    let f = SPEED_LEVELS[lv as usize];
    let axes: Vec<Value> = pad
        .and_then(|p| p.get("axes"))
        .and_then(|x| x.as_array())
        .map(|ax| {
            ax.iter()
                .map(|a| {
                    let a = a.as_f64().filter(|a| a.is_finite()).unwrap_or(0.0);
                    let x = a.clamp(-1.0, 1.0) * 50.0;
                    let left = if x < 0.0 { 50.0 + x } else { 50.0 };
                    json!([format!("{}%", jsmath::js_num(left)), format!("{}%", jsmath::js_num(x.abs()))])
                })
                .collect()
        })
        .unwrap_or_default();
    let standard = pad.and_then(|p| p.get("standard")).and_then(|x| x.as_bool()).unwrap_or(false);
    Ok(json!({
        "key": key,
        "cls": cls,
        "b": button_label(num("deadman")?),
        "speed": { "p": f * 100.0, "f": js_round(f * num("maxFeed")?), "z": js_round(f * num("maxFeedZ")?) },
        "live": pad.is_some(),
        "nonStd": pad.is_some() && !standard,
        "axes": axes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_and_panel() {
        let r = view(&json!({ "v": null, "enabled": true, "deadman": 4, "maxFeed": 2000, "maxFeedZ": 500 })).unwrap();
        assert_eq!(r["key"], "gp.st.noPad");
        assert_eq!(r["b"], "4 · LB / L1");
        let pad = json!({ "standard": true, "axes": [-0.5, 0.25, 2, null] });
        let v = json!({ "api": true, "pad": pad, "reason": null, "driving": true, "level": 3 });
        let r = view(&json!({ "v": v, "enabled": true, "deadman": 4, "maxFeed": 2000, "maxFeedZ": 500 })).unwrap();
        assert_eq!(r["cls"], "gp-status gp-driving");
        assert_eq!(r["axes"], json!([["25%", "25%"], ["50%", "12.5%"], ["50%", "50%"], ["50%", "0%"]]));
        let h = panel(&json!({ "tx": {} })).unwrap();
        assert!(h["html"]
            .as_str()
            .unwrap()
            .contains(r#"<select class="gp-select" id="gp-deadman"><option value="0">0 · A / ✕</option>"#));
    }
}
