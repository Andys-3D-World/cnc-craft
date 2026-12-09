// grblHAL settings info: only Rust (src-tauri/src/halinfo.rs, here in the WebAssembly build through src/grblhalInfo.ts) reads
// the $EG/$ES/$ESG replies now – the TypeScript reader is deleted. Its answers stay pinned in tests/fixtures/halinfo-cases.json.gz
// (written when TypeScript still read them); this test reads line by line like the app, `cargo test same_hal_info` reads
// the same lines in one go.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/halinfoRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import "./rustGen.ts"; // loads the WebAssembly
import { parseHalLine, flushHal, resetHal, swapHal, hal } from "../src/grblhalInfo.ts";

/** state after reading (like `halinfo::run`) */
const halSummary = (handled: boolean[]) => JSON.parse(JSON.stringify({ settings: [...hal.settings.values()], groups: [...hal.groups.entries()], handled }));

const file = new URL("./fixtures/halinfo-cases.json.gz", import.meta.url);

const EG = ["[SETTINGGROUP:0|0|Root]", "[SETTINGGROUP:1|0|General]", "[SETTINGGROUP:2|1|Control signals]", "[SETTINGGROUP:9|0|Limits]", "ok"];
const ES = [
  "[SETTING:0|1|Step pulse time|microseconds|6|#0.0|2.0||1|0]",
  "[SETTING:1|1|Step idle delay|milliseconds|5|####0||65535|0|0]",
  "[SETTING:2|1|Step pulse invert|axes|4||||0|0]",
  "[SETTING:5|9|Invert limit pins|axes|4||||1|0]",
  "[SETTING:10|1|Status report options||1|Position in machine coordinate,Buffer state,Line numbers,Feed & speed,Pin state,Work coordinate offset,Overrides,Probe coordinates,Buffer sync on WCO change,Parser state,Alarm substatus,Run substatus||||0]",
  "[SETTING:13|1|Report in inches||0||||0|0]",
  "[SETTING:22|9|Homing cycle| |2|Enable,Enable single axis commands,Homing on startup required,Set machine origin to 0,Two switches shares one input pin,Allow manual,Override locks,Keep homed status on reset,Use limit switches||||1|0]",
  "[SETTING:32|1|Mode of operation||3|Normal,Laser mode,Lathe mode|||1|0]",
  "[SETTING:70|1|Network services||1|Telnet,Websocket,HTTP,FTP,DNS,mDNS,SSDP,WebDAV|||1|0]",
  "[SETTING:320|1|Hostname||7|x(64)|||1|0]",
  "ok"
];
const ESG = [
  '"0","Step pulse time","microseconds","Step pulse time length in microseconds. Minimum 2.0",',
  '"1","Step idle delay","milliseconds","Sets a short hold delay when stopping to let dynamics settle before disabling steppers. Value 255 keeps motors enabled.",',
  '"10","Status report options","","Specifies optional data included in status reports.\\nIf Run substatus is enabled it may be used for simple probe protection.',
  "Note that Parser state will be sent separately after the status report and only on changes.\",",
  '"22","Homing cycle","","Enables homing cycle. Requires limit switches on axes to be automatically homed.',
  "When `Enable single axis commands` is checked, single axis homing can be performed by $H<axis letter> commands.",
  "When `Allow manual` is checked, axes not homed automatically may be homed manually by $H or $H<axis letter>.",
  "Override locks is for allowing a soft reset to disable `Homing on startup required`.\",",
  '"32","Mode of operation","","Laser mode: consecutive G1/2/3 commands will not halt when spindle speed is changed.\\nLathe mode: allows use of G7, G8, G96 and G97.",',
  '"999","Unknown here","mm","Only in $ESG",',
  "ok"
];

test("grblHAL settings info: pinned result for Rust (halinfo-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, lines: string[]) => {
    resetHal();
    const handled = lines.map(l => parseHalLine(l));
    flushHal();
    cases.push({ name, job: { lines }, want: halSummary(handled) });
  };
  add("full board", [...EG, ...ES, ...ESG]);
  add("with status lines between", [...EG, "<Idle|MPos:0.000,0.000,0.000|FS:0,0>", ...ES.slice(0, 4), "[MSG:Pgm End]", ...ES.slice(4), ...ESG]);
  add("windows line ends and spaces", [...EG, ...ES, ...ESG].map(l => "  " + l + "\r"));
  add("ok inside a long description", ['"5","Invert limit pins","axes","First line', "ok", "<Idle|MPos:0,0,0>", 'last line",', "ok"]);
  add("description cut by a new entry", ['"5","Invert","","no end here', '[SETTING:5|9|Invert limit pins|axes|4||||1|0]', '"6","Next","","text"']);
  add("description cut by another description", ['"5","Invert","","no end here', '"6","Next","","text",', '"7","Third","","open']);
  add("more than 40 lines", ['"8","Long","","start', ...Array.from({ length: 45 }, (_, i) => "line " + i), 'end",', '"9","After","","x",']);
  add("description ends with a quote only", ['"8","Q","","abc"', '"9","Q2","","multi', '"', "ok"]);
  add("quotes inside", ['"11","Name with \\"quote\\"","","He said "hi", then left",', '"12","a","b","c","d","e",', '"13","x","y"']);
  add("odd setting lines", [
    "[SETTING:abc|1|Bad id]", "[SETTING: 7|x|Spaced id|mm|z|||||]", "[SETTING:-3|2|Negative]", "[SETTING:4]", "[SETTING:]", "[SETTING:8|1|Name|unit|2|]",
    "[SETTING:9|1|Many labels||2|" + Array.from({ length: 40 }, (_, i) => " L" + i + " ").join(",") + "|||0]",
    "[SETTING:14|1|" + "N".repeat(150) + "|" + "u".repeat(40) + "|5||" + "1".repeat(40) + "|" + "9".repeat(35) + "|1]",
    "[SETTING:15|0|Zero group|mm|6.5|#.##|0|100|1|0]", "[SETTING:16|1|Reboot no|mm|5||||2]", "[SETTING:12345678901234567890|1|Huge id||5]",
    "[SETTING:17|1|Bracket ] inside|x|5]", "[SETTING:18|1|missing end", "[SETTINGGROUP:x|0|Bad group]", "[SETTINGGROUP:3|0|]", "[SETTINGGROUP:3|1|Renamed]",
    "[SETTINGGROUP:4|5|" + "G".repeat(100) + "]", "[SETTINGGROUP:5|0]"
  ]);
  add("same id twice keeps its place", ["[SETTING:1|1|First|||]", "[SETTING:2|1|Second|||]", '"1","x","y","desc for one",', "[SETTING:1|2|First again|mm|6]"]);
  add("description first, setting later", ['"40","Early","mm","comes before",', "[SETTING:40|1|Late|mm|5|||1]"]);
  add("backslash n and long text", ['"41","Long","","' + "Word \\n".repeat(400) + '",']);
  add("non-ASCII", ["[SETTINGGROUP:6|0|Größe ÄÖÜ]", "[SETTING:42|6|Geschwindigkeit ß|mm/min|6||0|5000|0]", '"42","Geschwindigkeit ß","mm/min","Beschreibung mit Umlauten: äöü – und einem Emoji 🙂",']);
  add("labels only for kinds 1 to 3", ["[SETTING:2|1|Step pulse invert|axes|4|X,Y,Z|||0|0]", "[SETTING:3|1|Choice|x|3| A , B |||0|0]"]);
  add("line breaks inside a line", ['"50","Name","","desc with \u2028 inside",', "[SETTING:51|1|Bad\rname|x|5]", '"52","Ok","","fine",', "[SETTINGGROUP:7|0|Group\u2029x]"]);
  add("nothing of it", ["ok", "error:3", "[MSG:Hello]", "[GC:G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0]", "", "   "]);
  add("more than 2000 settings", Array.from({ length: 2010 }, (_, i) => `[SETTING:${i}|1|S${i}|||5]`).concat(['"2005","late","","no room",', '"3","early","","fits",']));

  assert.ok(cases.length >= 15, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/halinfoRust.test.ts after a wanted change");
});

test("grblHAL settings info: each machine keeps its own (swapHal)", () => {
  resetHal();
  for (const l of [...EG, ...ES]) parseHalLine(l);
  hal.loaded = true;
  const a = halSummary([]);
  assert.ok(hal.settings.size > 5 && hal.groups.size === 4);
  swapHal("m1", "m2");
  assert.equal(hal.loaded, false);
  assert.equal(hal.settings.size, 0);
  parseHalLine("[SETTING:7|1|Only on two|||5]");
  hal.loaded = true;
  swapHal("m2", "m1");
  assert.equal(hal.loaded, true);
  assert.deepEqual(halSummary([]), a);
  // an open description is closed before switching
  parseHalLine('"0","Step pulse time","microseconds","open');
  swapHal("m1", "m2");
  assert.deepEqual([...hal.settings.keys()], [7]);
  swapHal(undefined, "m1");
  assert.equal(hal.settings.get(0)?.desc, "open");
  resetHal();
  assert.equal(hal.loaded, false);
  assert.equal(hal.settings.size, 0);
});
