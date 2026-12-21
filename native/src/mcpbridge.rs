//! BRÜCKE ZU CLAUDE: `cnc-craft-native --mcp` öffnet kein Fenster, sondern spricht das Model Context Protocol über stdin/stdout
//! (eine JSON-RPC-Nachricht je Zeile) und reicht Werkzeug-Aufrufe an das laufende Programm weiter (mcp.rs). Die Liste der
//! Werkzeuge kommt aus derselben Datei wie die Ausführung (mcptools.rs); so meldet sich der Server auch, wenn CNC Craft
//! noch nicht offen ist, und jeder Aufruf sagt dann, was zu tun ist.
//!
//! Von Hand statt mit dem Paket `rmcp` (Apache-2.0, würde passen): gebraucht werden vier Nachrichten, das Paket brächte
//! ein halbes Dutzend weitere mit.
use crate::{mcp, mcptools};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// Fassungen des Protokolls, für die diese Nachrichten gleich aussehen (neueste zuerst)
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub const OFF: &str = "CNC Craft is not reachable. Ask the user to open CNC Craft and to switch on \"AI access\" under Set up > Program (German: Einrichten > Programm > KI-Zugriff). It is off by default.";

/// Antwort auf eine Nachricht; None = Mitteilung, braucht keine. `call` führt ein Werkzeug aus
pub fn answer(m: &Value, call: &mut dyn FnMut(&str, &Value) -> Result<Value, String>) -> Option<Value> {
    let id = m.get("id").filter(|i| !i.is_null())?.clone();
    let method = m["method"].as_str()?;
    let ok = |r: Value| Some(json!({ "jsonrpc": "2.0", "id": id, "result": r }));
    let bad = |code: i64, t: &str| Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": t } }));
    match method {
        "initialize" => {
            let want = m["params"]["protocolVersion"].as_str().unwrap_or("");
            let v = VERSIONS.iter().find(|v| **v == want).unwrap_or(&VERSIONS[0]);
            ok(json!({
                "protocolVersion": v, "capabilities": { "tools": {} },
                "serverInfo": { "name": "cnc-craft", "title": "CNC Craft", "version": crate::updater::version() },
                "instructions": mcptools::INSTRUCTIONS,
            }))
        }
        "ping" => ok(json!({})),
        "tools/list" => ok(json!({ "tools": mcptools::list() })),
        "tools/call" => {
            let name = m["params"]["name"].as_str().unwrap_or("");
            if !mcptools::known(name) {
                return bad(-32602, "unknown tool");
            }
            let args = m["params"].get("arguments").filter(|a| !a.is_null()).cloned().unwrap_or_else(|| json!({}));
            let (content, err) = match call(name, &args) {
                Ok(v) if v["error"].is_string() => (vec![json!({ "type": "text", "text": v["error"] })], true),
                Ok(v) => {
                    let mut c = vec![json!({ "type": "text", "text": v["text"].as_str().unwrap_or("") })];
                    if let Some(p) = v["png"].as_str() {
                        c.push(json!({ "type": "image", "data": p, "mimeType": "image/png" }));
                    }
                    (c, false)
                }
                Err(e) => (vec![json!({ "type": "text", "text": e })], true),
            };
            ok(json!({ "content": content, "isError": err }))
        }
        _ => bad(-32601, "method not found"),
    }
}

/// Aufruf ans laufende Programm
pub fn forward(tool: &str, args: &Value) -> Result<Value, String> {
    let (at, token) = mcp::link().ok_or(OFF)?;
    let mut s = TcpStream::connect_timeout(&at, Duration::from_secs(3)).map_err(|_| OFF)?;
    let e = |e: std::io::Error| format!("CNC Craft did not answer: {e}");
    s.set_read_timeout(Some(Duration::from_secs(120))).map_err(e)?;
    s.write_all(format!("{}\n", json!({ "token": token, "tool": tool, "args": args })).as_bytes()).map_err(e)?;
    let mut line = String::new();
    BufReader::new(s.take(mcp::MAX_LINE)).read_line(&mut line).map_err(e)?;
    match serde_json::from_str(&line) {
        Ok(v) => Ok(v),
        Err(_) if line.is_empty() => Err(OFF.into()),
        Err(_) => Err("The answer of CNC Craft was cut off or too large. Ask for less at once.".into()),
    }
}

/// bis Claude die Leitung schließt
pub fn run() {
    let (stdin, mut out) = (std::io::stdin().lock(), std::io::stdout().lock());
    for line in stdin.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let r = match serde_json::from_str::<Value>(&line) {
            Ok(m) => answer(&m, &mut forward),
            Err(_) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "parse error" } })),
        };
        if let Some(r) = r {
            if writeln!(out, "{r}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(m: Value) -> Option<Value> {
        answer(&m, &mut |t, a| match t {
            "undo" => Ok(json!({ "text": a.to_string(), "png": null })),
            "view_drawing" => Ok(json!({ "text": "x", "png": "AAAA" })),
            "add_shapes" => Ok(json!({ "error": "no" })),
            _ => Err(OFF.into()),
        })
    }

    #[test]
    fn speaks_mcp() {
        let r = say(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } })).unwrap();
        assert_eq!((&r["id"], &r["result"]["protocolVersion"]), (&json!(1), &json!("2025-06-18")));
        assert!(r["result"]["capabilities"]["tools"].is_object());
        // an unknown version gets ours
        let r = say(json!({ "id": "a", "method": "initialize", "params": { "protocolVersion": "1999-01-01" } })).unwrap();
        assert_eq!(r["result"]["protocolVersion"], VERSIONS[0]);
        assert!(say(json!({ "method": "notifications/initialized" })).is_none());
        assert_eq!(say(json!({ "id": 2, "method": "ping" })).unwrap()["result"], json!({}));
        assert_eq!(say(json!({ "id": 3, "method": "resources/list" })).unwrap()["error"]["code"], -32601);
        assert!(say(json!({ "id": 4, "method": "tools/list" })).unwrap()["result"]["tools"].as_array().unwrap().len() > 10);
    }

    #[test]
    fn tool_results_and_refusals() {
        let call = |n: &str| say(json!({ "id": 5, "method": "tools/call", "params": { "name": n } })).unwrap();
        assert_eq!(call("undo")["result"], json!({ "content": [{ "type": "text", "text": "{}" }], "isError": false }));
        assert_eq!(call("view_drawing")["result"]["content"][1], json!({ "type": "image", "data": "AAAA", "mimeType": "image/png" }));
        assert_eq!(call("add_shapes")["result"]["isError"], true);
        assert_eq!(call("get_drawing")["result"]["content"][0]["text"], OFF);
        // not in the list: never passed on to the program
        for n in ["start", "connect", "x:toMachine", ""] {
            assert_eq!(call(n)["error"]["code"], -32602, "{n}");
        }
    }
}
