//! OBERFLÄCHE IN RUST – 2D-Ansicht (Weg A, seit 2.12.2026; Schalter „GPU“, src/view2dRust.ts).
//!
//! View2d zeichnet den Arbeitsbereich wie `drawEverything` in src/render.ts, aber über die Grafikkarte (WebGL2):
//! Hintergrund, Bett, Raster, Bett-Rand, die Formen (Farbe je Fräs-Modus, Laser-Ebene oder Drehbank; ausgewählte grün),
//! die Fräserbreite (Streifen um den Werkzeugradius versetzt, Bohrungen als Kreis, Taschen gefüllt – wie toolView.ts)
//! und die Füllung der Laser-Ebenen (gerade/ungerade wie beim Lasern).
//! Die Formen werden einmal zerlegt (shapes.rs, polyoffset.rs – dieselbe Rechnung wie überall) und liegen dann auf der
//! Grafikkarte; Verschieben und Zoomen ändern nur drei Zahlen. Gezeichnet werden nur Formen im Bild, beim Herauszoomen
//! mit weniger Punkten (Stufen, wie das Überspringen in tracePath), dazu die Lineal-Zahlen, Sperrzonen und Skizzen
//! (gestrichelt), „Werkzeug zu groß“, den roten Schein auf verbrauchter Fläche, die Material-Platte, das Fadenkreuz,
//! Haltestege, Plasma-Anfahrten, Spannplatz, Werkzeug-Reihe und Werkzeug-Marken (deco.rs). Den Rest (Auswahlrahmen,
//! Griffe) zeichnet das Fenster darüber.
//! Nur Anzeige – nichts geht an die Maschine.
// die Tabellen der Anschlusspläne (boards.rs) sind ein langes json!
#![recursion_limit = "512"]

#[path = "../src-tauri/src/generators.rs"]
#[allow(dead_code, unused_imports)]
mod generators;
mod about;
mod bh;
mod birth;
mod boards;
mod boxw;
mod bug;
mod ch;
mod cost;
mod dlg;
mod dv;
mod fam;
mod fbx;
mod font;
mod cam3dw;
mod choice;
mod facew;
mod formwin;
mod fold;
mod gear;
mod gref;
mod heal;
mod fixw;
mod qrw;
mod mtestw;
mod tracew;
mod engw;
mod txtw;
mod cmdw;
mod askw;
mod layerw;
mod cmdkw;
mod recipew;
mod stlw;
mod cmdl;
mod ngw;
mod simw;
mod d3w;
mod pseq;
mod macrun;
mod macrocalc;
// Überwachter Ordner und Handy-Ansicht
mod extras;
mod hjog;
mod gpad;
mod tcflow;
mod jobrun;
mod startlist;
mod chkrun;
mod connw;
mod zerohome;
mod edcmd;
mod edtools;
mod drawtools;
mod bedst;
mod contool;
mod dimtool;
mod ovdraw;
mod bezedit;
mod selst;
mod namegl;
mod gglue;
mod gens1;
mod gens2;
mod gens3;
mod gens4;
mod gens5;
mod edtools2;
mod texttool;
mod cornertool;
mod genedit;
mod histst;
// Verlauf-Leiste unter der Zeichenfläche: Art je Rückgängig-Schritt (histkind) und die Leiste selbst (histbar)
mod histkind;
mod histbar;
mod trimtool;
mod linkedw;
mod serialrun;
mod mtinsert;
mod box3dv;
mod d3gl1;
mod snapw;
mod cmdlhost;
mod qrshapes;
mod tcreadh;
mod d3rs;
mod costctl;
mod healh;
mod matdbh;
mod presetsh;
mod facingh;
mod stlh;
mod v3dh;
mod latlibh;
mod plibh;
mod llibh;
mod workh;
mod longh;
mod sheeth;
mod twoh;
mod lathh;
mod rlfh;
mod ctxh;
mod pcbh;
mod decoh;
// Werkzeug-Editor: Rechnungen und Reiter-Ablauf (vorher src/ui/toolEditor.ts)
mod toolh;
// Info & Updates: Ablauf (vorher src/ui/aboutDialog.ts)
mod abouth;
// Fehler melden: Ablauf (vorher src/ui/bugReportDialog.ts)
mod bugh;
// Sperrzone und USB-Suche: Abläufe (vorher src/ui/keepOutDialog.ts, portScanDialog.ts)
mod keeph;
mod porth;
// Material-Platte: Frage und freie Stelle (vorher src/ui/stockPanel.ts)
mod stockh;
// Schwebendes Werkzeug-Fenster: Rahmen und Tasten (vorher src/ui/toolPanel.ts)
mod toolpanelh;
// Frage-Fenster: Entscheidung (vorher askChoice in src/ui/unsavedDialog.ts)
mod choiceh;
// Sprachpaket laden, Vorlage speichern (vorher src/ui/languageMenu.ts)
mod languageh;
// Startseite (vorher src/ui/startPage.ts)
mod starth;
// Schriften: Ablauf (vorher src/ui/fontTester.ts)
mod fonth;
// 3D-Körper: Ablauf (vorher src/ui/bodyDialog.ts)
mod bodyh;
// Bearbeitungen der Auswahl: Liste auffrischen (vorher refreshOps in src/ui/opsPanel.ts)
mod opsh;
// Werkstatt-Sync: Fenster-Ablauf (vorher src/ui/syncDialog.ts)
mod synch;
// Laser-Ebenen und Plasma-Schnitte: Liste auffrischen (vorher laserPanel.ts / plasmaPanel.ts)
mod layerh;
// Emojis in allen Texten durch eigene Symbole ersetzen (vorher src/ui/emojiIcons.ts)
mod emojih;
// Großes Teil teilen: Inhalt des Fensters als HTML (vorher bodyHtml in src/ui/splitPanel.ts)
mod splith;
// 3D-Fräsen: Ablauf des Fensters (vorher src/ui/cam3dDialog.ts)
mod c3dh;
// Spannplätze: Sperrgrund, „Nullpunkt hierher“, Backen (vorher src/ui/placesPanel.ts)
mod placesh;
// Job fortsetzen: Ablauf des Fensters (vorher src/ui/resumeDialog.ts)
mod resh;
// X/Y antasten: Ablauf eines Versuchs (vorher src/ui/xyProbePanel.ts)
mod xyph;
// Antasten Z: Tasterplatte, Längensensor, Höhenkarte (vorher src/ui/probePanel.ts)
mod probeh;
// Makro-Knöpfe und Bearbeiten-Fenster: Ablauf (vorher src/ui/macroPanel.ts)
mod macroh;
// Werkzeugmagazin: Ablauf des Fensters (vorher src/ui/magazineDialog.ts)
mod maghx;
// Plotter-Bereich: Ergebnis, Vorschau, Speichern, Senden vorbereiten (vorher src/ui/plotterPanel.ts)
mod plotph;
// Firmware-Datei prüfen: Chip, Komplettdatei, Version (vorher src/ui/flashPage.ts)
mod flinsp;
// Eingangs-Lämpchen, Endschalter-Test, Freigeben (vorher src/ui/pinLeds.ts)
mod pinh;
// Maschinen-Assistent: Laden, Wechsel der Art, Fenster, Übernehmen (vorher src/ui/machineWizard.ts)
mod mwflow;
// WLAN einrichten: Prüfen, Suchen, Senden, Neustart (vorher src/ui/wifiSetup.ts)
mod wifih;
// Reiter „Einstellungen ($$)“: Lesen, Schreiben, Sichern, Werkseinstellung (vorher src/ui/settingsPage.ts)
mod settingsh;
mod simscene;
mod mattile;
mod bugrep;
mod propin;
mod tips;
mod sections;
mod unitset;
mod mousew;
mod unitfld;
mod ngview;
mod recentw;
mod projsafe;
mod setstore;
mod updw;
mod libbak;
mod lsync;
mod stlins;
mod impmgr;
mod wcssync;
mod jobflow;
mod pltsend;
mod machinfo;
mod splitjob;
mod cutset;
mod stllayw;
mod mesheditw;
mod ownlines;
#[allow(dead_code)]
#[path = "../src-tauri/src/textwrap.rs"]
mod textwrap;
#[path = "../src-tauri/src/calc.rs"]
#[allow(dead_code)]
mod calc;
mod calcfld;
#[path = "../src-tauri/src/parttpl.rs"]
#[allow(dead_code)]
mod parttpl;
mod ownw;
#[allow(dead_code)] // stored/insert laufen im Hauptprogramm und in src-wasm, hier nur die Prüfung
#[path = "../src-tauri/src/gcodelines.rs"]
mod gcodelines;
#[allow(dead_code)]
#[path = "../src-tauri/src/spindlestart.rs"]
pub(crate) mod spindlestart;
#[allow(dead_code)]
#[path = "../src-tauri/src/twoside3d.rs"]
mod twoside3d;
#[path = "../src-tauri/src/undercut.rs"]
mod undercut;
#[path = "../src-tauri/src/facepick.rs"]
mod facepick;
#[path = "../src-tauri/src/meshfix.rs"]
mod meshfix;
#[path = "../src-tauri/src/meshlayers.rs"]
mod meshlayers;
#[path = "../src-tauri/src/stlslice.rs"]
#[allow(dead_code)]
mod stlslice;
#[path = "../src-wasm/stlshade.rs"]
mod stlshade;
// HTML der Fenster „Laser-Ebene“ / „Plasma-Schnitt“ (dieselbe Datei wie in src-wasm, dort mit Zeichen-Test)
#[path = "../src-wasm/layerdlg.rs"]
mod layerdlg;
#[allow(dead_code)]
#[path = "../src-wasm/rightpanel.rs"]
mod rightpanel;
mod hinge;
mod joint;
mod keepw;
mod long;
mod lt;
mod lathelib;
mod lathew;
mod mandala;
mod matdb;
mod name;
mod orn;
mod pcb;
mod port;
mod body;
mod laserlib;
mod tooled;
mod plasmalib;
mod presets;
mod pz;
mod relief;
mod resw;
mod magw;
mod macrow;
mod wsw;
mod mwz;
mod wifiw;
mod machw;
mod sheetw;
mod toolpw;
mod splitw;
mod reimpw;
mod twow;
mod toolform;
mod menuw;
mod jobw;
mod jobdlg;
mod smallw;
mod slw;
mod tcw;
mod camw;
mod camtech;
mod camwarp;
mod camalign;
mod matw;
mod fontpick;
mod typedw;
mod resizew;
mod flyw;
mod serialw;
mod rpwire;
mod rpsub;
mod postw;
mod stockw;
mod plotw;
mod plasmaw;
mod rotaryw;
mod laserw;
mod placesw;
mod opsw;
mod panelsw;
mod twosidedw;
mod topw;
mod mprofw;
mod splitpw;
mod reimppw;
mod toolpkw;
mod gendlgw;
mod exportw;
mod photow;
mod spindlew;
mod probew;
mod xyprobew;
mod vfdw;
mod tcdlgw;
mod gamepadw;
mod startchkw;
mod jobtoolw;
mod wiringpw;
mod camzerow;
mod flashpw;
#[path = "../src-tauri/src/sheetpage.rs"]
#[allow(dead_code)]
mod sheetpage;
#[path = "../src-tauri/src/remnants.rs"]
mod remnants;
#[path = "../src-wasm/serialtext.rs"]
#[allow(dead_code, unused_imports)]
mod serialtext;
/// nur js_trim aus src-wasm/wifiplan.rs (für serialtext.rs) – dieselben Zeilen wie dort, ohne den Rest des WLAN-Plans
mod wifiplan {
    /// Leerraum wie `\s` / trim() in JavaScript (ohne U+0085, mit U+FEFF)
    pub fn js_ws(c: char) -> bool {
        c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
    }
    pub fn js_trim(s: &str) -> &str {
        s.trim_matches(js_ws)
    }
}
#[path = "../src-tauri/src/inputs.rs"]
#[allow(dead_code, unused_imports)]
mod inputs;
#[path = "../src-tauri/src/materialdetect.rs"]
#[allow(dead_code, unused_imports)]
mod materialdetect;
#[path = "../src-tauri/src/cameramath.rs"]
#[allow(dead_code, unused_imports)]
mod cameramath;
mod jsval;
#[path = "../src-wasm/camwin.rs"]
#[allow(dead_code)]
mod camcalc;
#[path = "../src-wasm/tcread.rs"]
#[allow(dead_code)]
mod tcread;
#[path = "../src-wasm/shapelib.rs"]
#[allow(dead_code)]
mod shapecalc;
mod flashw;
mod wiringw;
mod bedbar;
mod sb;
mod scale;
mod shelf;
mod slot;
mod stl;
mod sync;
mod settingsw;
mod sp;
mod tc;
mod themes;
mod vent;
mod view3d;
mod wt;
#[path = "../src-tauri/src/xyprobe.rs"]
#[allow(dead_code)]
mod xyprobe;
#[path = "../src-tauri/src/gcodesim.rs"]
#[allow(dead_code, unused_imports)]
mod gcodesim;
mod beds;
mod d3;
mod chunks;
mod machmesh;
mod lathemesh;
mod toolmeshw;
#[path = "../src-tauri/src/earcut.rs"]
#[allow(dead_code, unused_imports)]
mod earcut;
mod simmat;
mod simpaths;
mod look;
mod viewer3d;
mod box3d;
mod deco;
mod overlay;
mod images;
#[path = "../src-tauri/src/jsmath.rs"]
#[allow(dead_code, unused_imports)]
mod jsmath;
#[path = "../src-tauri/src/polyoffset.rs"]
#[allow(dead_code, unused_imports)]
mod polyoffset;
#[path = "../src-tauri/src/polyclip.rs"]
#[allow(dead_code, unused_imports)]
mod polyclip;
#[path = "../src-tauri/src/foldbox.rs"]
#[allow(dead_code, unused_imports)]
mod foldbox;
#[path = "../src-tauri/src/joints.rs"]
#[allow(dead_code, unused_imports)]
mod joints;
#[path = "../src-tauri/src/slotparts.rs"]
#[allow(dead_code, unused_imports)]
mod slotparts;
#[path = "../src-tauri/src/ornament.rs"]
#[allow(dead_code, unused_imports)]
mod ornament;
#[path = "../src-tauri/src/landscape.rs"]
#[allow(dead_code, unused_imports)]
mod landscape;
#[path = "../src-tauri/src/toolmesh.rs"]
#[allow(dead_code, unused_imports)]
mod toolmesh;
#[path = "../src-tauri/src/nameconnect.rs"]
#[allow(dead_code, unused_imports)]
mod nameconnect;
#[path = "../src-tauri/src/seasonshapes.rs"]
#[allow(dead_code, unused_imports)]
mod seasonshapes;
#[path = "../src-tauri/src/shapebox.rs"]
#[allow(dead_code, unused_imports)]
mod shapebox;
#[path = "../src-tauri/src/boxgen.rs"]
#[allow(dead_code, unused_imports)]
mod boxgen;
#[path = "../src-tauri/src/puzzle.rs"]
#[allow(dead_code, unused_imports)]
mod puzzle;
#[path = "../src-tauri/src/shapes.rs"]
#[allow(dead_code, unused_imports)]
mod shapes;
#[path = "../src-tauri/src/birdhouse.rs"]
#[allow(dead_code, unused_imports)]
mod birdhouse;
#[path = "../src-tauri/src/testcard.rs"]
#[allow(dead_code, unused_imports)]
mod testcard;
#[path = "../src-tauri/src/singleline.rs"]
#[allow(dead_code, unused_imports)]
mod singleline;
#[path = "../src-tauri/src/gcodelint.rs"]
#[allow(dead_code, unused_imports)]
mod gcodelint;
#[path = "../src-tauri/src/importdxf.rs"]
#[allow(dead_code, unused_imports)]
mod importdxf;
#[path = "../src-tauri/src/importsvg.rs"]
#[allow(dead_code, unused_imports)]
mod importsvg;
#[path = "../src-tauri/src/importplt.rs"]
#[allow(dead_code, unused_imports)]
mod importplt;
#[path = "../src-tauri/src/familydeco.rs"]
#[allow(dead_code, unused_imports)]
mod familydeco;
#[path = "../src-tauri/src/shadowbox.rs"]
#[allow(dead_code, unused_imports)]
mod shadowbox;
#[path = "../src-tauri/src/lettertopper.rs"]
#[allow(dead_code, unused_imports)]
mod lettertopper;
#[path = "../src-tauri/src/wordtiles.rs"]
#[allow(dead_code, unused_imports)]
mod wordtiles;
#[path = "../src-tauri/src/candyholder.rs"]
#[allow(dead_code, unused_imports)]
mod candyholder;
#[path = "../src-tauri/src/birthletter.rs"]
#[allow(dead_code, unused_imports)]
mod birthletter;
#[path = "../src-tauri/src/smallparts.rs"]
#[allow(dead_code, unused_imports)]
mod smallparts;
#[path = "../src-tauri/src/geargen.rs"]
#[allow(dead_code, unused_imports)]
mod geargen;

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use wasm_bindgen::prelude::*;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext as GL, WebGlBuffer, WebGlProgram, WebGlTexture, WebGlUniformLocation, WebGlVertexArrayObject};

/// Welt-Pixel je mm (wie MM_TO_PIXEL in render.ts)
const MM_TO_PIXEL: f64 = 2.0;

/// Linien als Kapseln (runde Enden und Ecken, weiche Kanten). Breite > 0: Bildschirm-Pixel (CSS, mal u_dpr); < 0: Welt-Pixel
/// (Fräserbreite – wächst mit dem Zoom, mindestens 1 Pixel)
const LINE_VS: &str = r#"#version 300 es
in vec2 a_p0; in vec2 a_p1; in float a_w; in vec4 a_col; in vec3 a_dash;
uniform vec2 u_canvas; uniform float u_scale; uniform vec2 u_off; uniform float u_bedh; uniform float u_dpr;
out vec4 v_col; out vec2 v_px; flat out vec2 v_a; flat out vec2 v_b; flat out float v_hw; flat out vec3 v_dash; flat out int v_caps;
vec2 scr(vec2 p) { return vec2(p.x * u_scale + u_off.x, (u_bedh - p.y) * u_scale + u_off.y); }
void main() {
  vec2 s0 = scr(a_p0), s1 = scr(a_p1), d = s1 - s0;
  float l = length(d);
  vec2 t = l > 1e-6 ? d / l : vec2(1.0, 0.0), n = vec2(-t.y, t.x);
  float w = a_w < 0.0 ? max(u_dpr, -a_w * u_scale) : a_w * u_dpr;
  // durchgehende Linie: a_dash.x = Mindestbreite (CSS-Pixel), a_dash.z = flache Enden (1 Anfang, 2 Ende)
  if (a_dash.y <= 0.0) w = max(w, a_dash.x * u_dpr);
  float hw = w * 0.5, e = hw + 1.0;
  float along = (gl_VertexID < 2) ? 0.0 : 1.0, side = (gl_VertexID == 0 || gl_VertexID == 2) ? -1.0 : 1.0;
  vec2 p = mix(s0, s1, along) + n * side * e + t * (along * 2.0 - 1.0) * e;
  gl_Position = vec4(p.x / u_canvas.x * 2.0 - 1.0, 1.0 - p.y / u_canvas.y * 2.0, 0.0, 1.0);
  v_col = a_col; v_px = p; v_a = s0; v_b = s1; v_hw = hw;
  // gestrichelt: Weg bis zum Anfang des Stücks (Bildschirm-Pixel), Strich und Lücke (CSS-Pixel mal u_dpr); 0 = durchgehend
  v_dash = vec3(a_dash.x * u_scale, a_dash.yz * u_dpr);
  v_caps = a_dash.y > 0.0 ? 0 : int(a_dash.z + 0.5);
}"#;
const LINE_FS: &str = r#"#version 300 es
precision highp float;
in vec4 v_col; in vec2 v_px; flat in vec2 v_a; flat in vec2 v_b; flat in float v_hw; flat in vec3 v_dash; flat in int v_caps; out vec4 o;
uniform float u_hard;
void main() {
  vec2 ab = v_b - v_a, ap = v_px - v_a;
  float t = dot(ap, ab) / max(dot(ab, ab), 1e-9), h = clamp(t, 0.0, 1.0);
  // flache Enden (lineCap butt) am Anfang bzw. Ende eines Zugs
  if (((v_caps & 1) != 0 && t < 0.0) || ((v_caps & 2) != 0 && t > 1.0)) discard;
  float c = clamp(v_hw + 0.5 - length(ap - ab * h), 0.0, 1.0);
  // Strichel wie setLineDash mit runden Enden: Abstand zum nächsten Strich entlang der Linie und quer dazu
  if (v_dash.y > 0.0) {
    float per = v_dash.y + v_dash.z, u = mod(v_dash.x + t * length(ab), per);
    float da = u < v_dash.y ? 0.0 : min(u - v_dash.y, per - u);
    float dp = length(ap - ab * t);
    c = min(c, clamp(v_hw + 0.5 - sqrt(da * da + dp * dp), 0.0, 1.0));
  }
  // Fräserbreite: harte Kante – jedes Pixel ganz oder gar nicht, sonst blockiert ein weicher Rand (Schablone „jedes Pixel
  // einmal“) das nächste Stück, und die runden Enden der Stücke bleiben als Kreisbögen sichtbar (gefunden von Andreas)
  if (u_hard > 0.5) { if (c < 0.5) discard; c = 1.0; }
  if (c <= 0.0) discard;
  float a = v_col.a * c;
  o = vec4(v_col.rgb * a, a);
}"#;
/// Flächen (Fächer für die Schablone, Deckel in einer Farbe)
const FILL_VS: &str = r#"#version 300 es
in vec2 a_pos;
uniform vec2 u_canvas; uniform float u_scale; uniform vec2 u_off; uniform float u_bedh;
void main() {
  vec2 p = vec2(a_pos.x * u_scale + u_off.x, (u_bedh - a_pos.y) * u_scale + u_off.y);
  gl_Position = vec4(p.x / u_canvas.x * 2.0 - 1.0, 1.0 - p.y / u_canvas.y * 2.0, 0.0, 1.0);
}"#;
const FILL_FS: &str = r#"#version 300 es
precision mediump float;
uniform vec4 u_col; out vec4 o;
void main() { o = vec4(u_col.rgb * u_col.a, u_col.a); }"#;

/// Bilder in Welt-Lage (verbrauchte Fläche der Platte, getönte Rechtecke): Ecke + Bildlage, Bild mal Farbe
const TEX_VS: &str = r#"#version 300 es
in vec4 a_pv;
uniform vec2 u_canvas; uniform float u_scale; uniform vec2 u_off; uniform float u_bedh; out vec2 v_uv;
void main() {
  vec2 p = vec2(a_pv.x * u_scale + u_off.x, (u_bedh - a_pv.y) * u_scale + u_off.y);
  gl_Position = vec4(p.x / u_canvas.x * 2.0 - 1.0, 1.0 - p.y / u_canvas.y * 2.0, 0.0, 1.0);
  v_uv = a_pv.zw;
}"#;
const TEX_FS: &str = r#"#version 300 es
precision mediump float;
in vec2 v_uv; uniform sampler2D u_tex; uniform vec4 u_col; out vec4 o;
void main() { vec4 c = texture(u_tex, v_uv) * u_col; if (c.a <= 0.0) discard; o = vec4(c.rgb * c.a, c.a); }"#;

/// Material-Platte (stock.ts): Lage und Raster in mm, verbrauchte Zellen als Bild
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct StockInfo {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    cell: f64,
    cols: u32,
    rows: u32,
    /// verbrauchte Fläche zeigen (Schalter an und etwas verbraucht)
    used: bool,
    /// Plattenumriss zeigen (Platte kleiner/größer als der Arbeitsraum oder verschoben)
    outline: bool,
    /// eingetragenes Rohteil: Fläche leicht tönen
    own: bool,
}

/// Lineal-Zahlen: Zeichen aus einem kleinen Bild (einmal mit derselben Schrift gemalt wie im Fenster), Bildschirm-Pixel
const TEXT_VS: &str = r#"#version 300 es
in vec4 a_pv;
uniform vec2 u_canvas; out vec2 v_uv;
void main() {
  gl_Position = vec4(a_pv.x / u_canvas.x * 2.0 - 1.0, 1.0 - a_pv.y / u_canvas.y * 2.0, 0.0, 1.0);
  v_uv = a_pv.zw;
}"#;
const TEXT_FS: &str = r#"#version 300 es
precision mediump float;
in vec2 v_uv; uniform sampler2D u_tex; uniform vec4 u_col; out vec4 o;
void main() { float a = texture(u_tex, v_uv).a * u_col.a; if (a <= 0.0) discard; o = vec4(u_col.rgb * a, a); }"#;
/// Zeichen der Lineal-Zahlen und die Schrift (wie render.ts: ctx.font = "10px monospace")
const GLYPHS: &str = "0123456789.-";
const LABEL_PX: f64 = 10.0;
/// Zelle je Zeichen im Bild (CSS-Pixel, mal Bildschirm-Faktor): Grundlinie 12 px unter der Oberkante, 1 px Rand links
const CELL_H: f64 = 16.0;
const CELL_BASE: f64 = 12.0;

/// Lineal-Schritte wie render.ts: in mm, oder bei Zoll in runden Zoll-Schritten (gerechnet wird weiter in mm)
fn grid_steps(px_per_mm: f64, inch: bool) -> (f64, f64) {
    let unit = if inch { 25.4 } else { 1.0 };
    let base: [f64; 8] = if inch { [0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0, 50.0] } else { [0.1, 0.5, 1.0, 5.0, 10.0, 50.0, 100.0, 500.0] };
    let steps = base.map(|s| s * unit);
    let minor = steps.iter().copied().find(|s| s * px_per_mm >= 8.0).unwrap_or(steps[7]);
    let major = steps.iter().copied().find(|&s| s >= minor * 5.0 && s * px_per_mm >= 50.0).unwrap_or(minor * 10.0);
    (minor, major)
}

type Rgba = [u8; 4];
type Seg = [f32; 4];
type Loop = Vec<[f32; 2]>;

/// CSS-Farbe lesen: #rgb, #rrggbb, #rrggbbaa, rgb(…), rgba(…)
fn css(c: &str) -> Rgba {
    let c = c.trim();
    let hex = |s: &str| u8::from_str_radix(s, 16).unwrap_or(0);
    if let Some(h) = c.strip_prefix('#') {
        if !h.is_ascii() {
            return [0, 0, 0, 255];
        }
        return match h.len() {
            3 => {
                let d: Vec<u8> = h.chars().map(|ch| hex(&ch.to_string()) * 17).collect();
                [d[0], d[1], d[2], 255]
            }
            6 => [hex(&h[0..2]), hex(&h[2..4]), hex(&h[4..6]), 255],
            8 => [hex(&h[0..2]), hex(&h[2..4]), hex(&h[4..6]), hex(&h[6..8])],
            _ => [0, 0, 0, 255],
        };
    }
    if let (Some(a), Some(b)) = (c.find('('), c.rfind(')')) {
        if a < b {
            let v: Vec<f64> = c[a + 1..b].split(',').filter_map(|s| s.trim().parse().ok()).collect();
            if v.len() >= 3 {
                let al = v.get(3).copied().unwrap_or(1.0);
                return [v[0] as u8, v[1] as u8, v[2] as u8, (al.clamp(0.0, 1.0) * 255.0).round() as u8];
            }
        }
    }
    [0, 0, 0, 255]
}
fn with_alpha(c: Rgba, a: f64) -> Rgba {
    [c[0], c[1], c[2], (c[3] as f64 * a).round() as u8]
}

/// Farbe je Fräs-Modus (modeColor in render.ts)
fn mode_color(mode: &str, light: bool) -> Rgba {
    if light {
        match mode {
            "inside" => return css("#d08a00"),
            "on-line" => return css("#00a383"),
            "drill" => return css("#3c9a00"),
            _ => {}
        }
    }
    css(match mode {
        "inside" => "#ffc107",
        "outside" => "#1e90ff",
        "on-line" => "#00ffcc",
        "pocket" => "#ff4d4d",
        "vcarve" => "#e05cff",
        "vplug" => "#ff9f1c",
        "drill" => "#7CFC00",
        "face" => "#c8a165",
        _ => "#6d4aff",
    })
}

/// Feinheit der Stufen (Welt-Pixel): Punkte, die näher beieinander liegen, fallen weg. Gezeichnet wird die gröbste Stufe,
/// deren Abstand auf dem Bildschirm unter einem halben Pixel bleibt – sieht gleich aus (wie tracePath in render.ts)
const TOL: [f64; 4] = [0.0, 0.5, 2.0, 8.0];
/// Deckkraft der Fräserbreite (toolView.ts) und der Laser-Füllung (render.ts)
const BAND_ALPHA: f64 = 0.22;
const LASER_FILL_ALPHA: f64 = 0.28;

/// Eine Form, schon zerlegt (Welt-Pixel)
struct Geo {
    mode: String,
    /// eigene Linienfarbe (Laser-Ebene, Drehbank) statt der Farbe des Fräs-Modus
    stroke: Option<Rgba>,
    /// Umriss samt Fräserbreite (zum Weglassen außerhalb des Bildes)
    bbox: [f64; 4],
    /// Linien je Feinheits-Stufe
    segs: [Vec<Seg>; 4],
    /// Fräserbreite: Mittellinie, Breite (Welt-Pixel), Farbe
    band: Vec<Seg>,
    band_w: f32,
    band_col: Rgba,
    /// Tasche: Fläche (gerade/ungerade)
    pocket: Vec<Loop>,
    /// Laser-Ebene mit Füllung: Ebene, Farbe, Flächen
    lfill: Option<(String, Rgba, Vec<Loop>)>,
    /// Werkzeug passt nicht hinein (rot gestrichelt über der Linie, wie markTooBig in toolView.ts)
    too_big: bool,
    /// Art: normale Form, Sperrzone (rot gestrichelt, leicht gefüllt) oder Skizze eines 3D-Körpers (grau gestrichelt)
    style: Style,
    /// liegt auf schon verbrauchter Fläche der Platte (roter Schein unter der Linie)
    used: bool,
    /// Umriss je Pfad mit Weg ab Pfad-Anfang (für Strichel) – nur bei Sperrzonen, Skizzen und „Werkzeug zu groß“
    outline: Vec<Vec<(Seg, f32)>>,
    /// Haltestege (toolView.ts drawTabs): je Steg ein Zug in Welt-Pixeln; Breite in Welt-Pixeln (mindestens 5 Bildschirm-
    /// Pixel; 0 = 5 Bildschirm-Pixel wie beim Laser); beim Laser über den Linien, sonst darunter
    tabs: Vec<Vec<[f32; 2]>>,
    tab_w: f32,
    tab_over: bool,
    /// Plasma: Anfahrbahnen, Einstiche, Richtung (plasmaCam.ts drawPlasmaLeads) – gerechnet hat Rust (cutplan.rs)
    leads: Option<Leads>,
    /// Materialansicht (materialView.ts): Linienbreite in Welt-Pixeln (0 = keine Kontur) und Mindestbreite (CSS-Pixel)
    mat: Option<(f32, f32)>,
}

/// Plasma-Anfahrten einer Form in Welt-Pixeln
struct Leads {
    col: Rgba,
    /// Anfahrbahn (Einstich → Start) und Ausfahrbahn (gestrichelt)
    lines: Vec<Seg>,
    outs: Vec<Seg>,
    /// Einstichpunkte; Pfeil vom Start zum nächsten Punkt; Ankörn-Punkt
    pierces: Vec<[f64; 2]>,
    arrows: Vec<([f64; 2], [f64; 2])>,
    spot: Option<[f64; 2]>,
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Normal,
    Keep,
    Sketch,
}

fn segs_of(pts: &[[f64; 2]], closed: bool, out: &mut Vec<Seg>) {
    if pts.len() < 2 {
        return;
    }
    for w in pts.windows(2) {
        out.push([w[0][0] as f32, w[0][1] as f32, w[1][0] as f32, w[1][1] as f32]);
    }
    if closed {
        let (a, b) = (pts[pts.len() - 1], pts[0]);
        out.push([a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32]);
    }
}
fn to_loop(pts: &[[f64; 2]]) -> Loop {
    pts.iter().map(|p| [p[0] as f32, p[1] as f32]).collect()
}
fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(f64::NAN)
}
fn xy(p: &shapes::Pt) -> [f64; 2] {
    [p.x, p.y]
}
fn ring(cx: f64, cy: f64, r: f64) -> Vec<[f64; 2]> {
    shapes::make_ellipse_points(cx, cy, r, r).iter().map(xy).collect()
}

fn geo_of(s: &Value) -> Geo {
    let mut segs: [Vec<Seg>; 4] = Default::default();
    let mut bbox = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let kind = s.get("type").and_then(|x| x.as_str()).unwrap_or("");
    let paths = shapes::shape_to_paths(s);
    for p in &paths {
        let n = p.pts.len();
        if n < 2 {
            continue;
        }
        for q in &p.pts {
            if q.x.is_finite() && q.y.is_finite() {
                bbox = [bbox[0].min(q.x), bbox[1].min(q.y), bbox[2].max(q.x), bbox[3].max(q.y)];
            }
        }
        for (lvl, tol) in TOL.iter().enumerate() {
            // Punkte überspringen, die in beiden Richtungen näher als tol liegen; der letzte bleibt immer
            let mut keep: Vec<&shapes::Pt> = vec![&p.pts[0]];
            for (i, q) in p.pts.iter().enumerate().skip(1) {
                let l = keep[keep.len() - 1];
                if i + 1 < n && (q.x - l.x).abs() < *tol && (q.y - l.y).abs() < *tol {
                    continue;
                }
                keep.push(q);
            }
            if p.closed {
                keep.push(&p.pts[0]);
            }
            for w in keep.windows(2) {
                segs[lvl].push([w[0].x as f32, w[0].y as f32, w[1].x as f32, w[1].y as f32]);
            }
        }
    }
    let mode = s.get("millingMode").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let stroke = s.get("stroke").and_then(|x| x.as_str()).map(css);
    let pts: Vec<[f64; 2]> = s.get("points").and_then(|p| p.as_array()).map(|a| a.iter().map(|q| [num(q, "x"), num(q, "y")]).collect()).unwrap_or_default();
    let closed = s.get("closed").map(|x| x.as_bool().unwrap_or(!x.is_null())).unwrap_or(false);
    let (x, y, w) = (num(s, "x"), num(s, "y"), num(s, "w"));

    // Fräserbreite (drawToolBands in toolView.ts)
    let (mut band, mut band_w, mut band_col, mut pocket, mut too_big) = (vec![], 0.0f32, [0u8; 4], vec![], false);
    // Bahn, auf der die Haltestege liegen (Fräse/Plasma: erste versetzte Kontur; nicht bei Taschen)
    let (mut tab_ring, mut tab_r): (Option<Vec<[f64; 2]>>, f64) = (None, 0.0);
    let tool = s.get("band").filter(|b| b.is_object());
    let m = if mode.is_empty() { "outside" } else { mode.as_str() };
    if let Some(t) = tool {
        let d = num(t, "d");
        if d > 0.0 && m != "vcarve" && m != "vplug" {
            let r_px = d / 2.0 * MM_TO_PIXEL;
            band_w = (d * MM_TO_PIXEL) as f32;
            band_col = with_alpha(t.get("color").and_then(|c| c.as_str()).map(css).unwrap_or([128, 128, 128, 255]), BAND_ALPHA);
            let sign = match m {
                "outside" => 1.0,
                "inside" | "pocket" => -1.0,
                _ => 0.0,
            };
            if m == "drill" {
                // Bohrung: Fräser-Kreis in der Mitte der Form
                let (cx, cy) = if kind == "circle" { (x, y) } else { ((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0) };
                if cx.is_finite() && cy.is_finite() {
                    band.push([cx as f32, cy as f32, cx as f32, cy as f32]);
                }
            } else {
                match kind {
                    "circle" => {
                        let r = w.abs() + sign * r_px;
                        if r > 0.01 {
                            segs_of(&ring(x, y, r), true, &mut band);
                            if sign != 0.0 && m != "pocket" {
                                tab_ring = Some(ring(x, y, r));
                            }
                        } else {
                            too_big = true;
                        }
                    }
                    "polyline" if pts.len() > 1 => {
                        if !closed || sign == 0.0 {
                            segs_of(&pts, closed, &mut band);
                        } else {
                            let simple = polyoffset::simplify_polygon(&pts, 0.05);
                            let loops = polyoffset::offset_polygon(&simple, sign * r_px, 0.05);
                            if loops.is_empty() {
                                too_big = true;
                            }
                            for l in &loops {
                                segs_of(l, true, &mut band);
                            }
                            if m != "pocket" {
                                tab_ring = loops.first().cloned();
                            }
                        }
                    }
                    "line" => segs_of(&[[x, y], [x + w, y + num(s, "h")]], false, &mut band),
                    "arc" => {
                        if let Some(g) = shapes::arc_geometry(s) {
                            let r = g.r + if m == "pocket" { 0.0 } else { sign * r_px };
                            if r > 0.01 {
                                let n = ((g.sweep.abs() * 24.0).ceil() as usize).max(8);
                                let a: Vec<[f64; 2]> = (0..=n).map(|i| {
                                    let t = g.start + g.sweep * (i as f64 / n as f64);
                                    [g.cx + r * t.cos(), g.cy + r * t.sin()]
                                }).collect();
                                segs_of(&a, false, &mut band);
                            } else {
                                too_big = true;
                            }
                        }
                    }
                    _ => {}
                }
            }
            // Tasche: die ganze Fläche wird abgetragen
            if m == "pocket" {
                if kind == "circle" {
                    pocket.push(to_loop(&ring(x, y, w.abs())));
                } else if kind == "polyline" && closed && pts.len() > 2 {
                    pocket.push(to_loop(&pts));
                }
            }
            if bbox[0].is_finite() {
                bbox = [bbox[0] - r_px, bbox[1] - r_px, bbox[2] + r_px, bbox[3] + r_px];
            }
            tab_r = r_px;
        }
    }

    // Laser-Ebene mit Füllung (drawLaserFills in render.ts): geschlossene Formen, gerade/ungerade je Ebene
    let lfill = s.get("fill").filter(|f| f.is_object()).and_then(|f| {
        let group = f.get("group").and_then(|g| g.as_str())?.to_string();
        let base = f.get("color").and_then(|c| c.as_str()).map(css).unwrap_or([255, 64, 64, 255]);
        // raw: Farbe mit eigener Deckkraft (Materialansicht), sonst die Laser-Füllung leicht durchsichtig
        let col = if f.get("raw").and_then(|r| r.as_bool()).unwrap_or(false) { base } else { with_alpha(base, LASER_FILL_ALPHA) };
        let loops = match kind {
            "circle" => vec![to_loop(&ring(x, y, w.abs()))],
            "polyline" if closed && pts.len() > 2 => vec![to_loop(&pts)],
            "rect" => paths.iter().map(|p| to_loop(&p.pts.iter().map(xy).collect::<Vec<_>>())).collect(),
            _ => vec![],
        };
        Some((group, col, loops))
    });
    let style = match s.get("kind").and_then(|k| k.as_str()) {
        Some("keep") => Style::Keep,
        Some("sketch") => Style::Sketch,
        _ => Style::Normal,
    };
    let used = style == Style::Normal && s.get("used").and_then(|u| u.as_bool()).unwrap_or(false);
    // Umriss mit Weg ab Anfang: Strichel laufen über die Ecken weiter und fangen je Pfad neu an (wie im Fenster)
    let outline = if style != Style::Normal || too_big {
        paths
            .iter()
            .filter(|p| p.pts.len() > 1)
            .map(|p| {
                let mut v: Vec<[f64; 2]> = p.pts.iter().map(xy).collect();
                // markTooBig zieht Polylinien immer geschlossen
                if p.closed || (style == Style::Normal && kind == "polyline") {
                    v.push(v[0]);
                }
                let mut d = 0.0;
                v.windows(2)
                    .map(|w| {
                        let s = ([w[0][0] as f32, w[0][1] as f32, w[1][0] as f32, w[1][1] as f32], d as f32);
                        d += hypot(w[1][0] - w[0][0], w[1][1] - w[0][1]);
                        s
                    })
                    .collect()
            })
            .collect()
    } else {
        vec![]
    };
    // Haltestege: Fräse (mit Höhe), Plasma (ohne) auf der Bahn; Laser direkt auf der Kontur
    let (mut tabs, mut tab_w, mut tab_over) = (vec![], 0.0f32, false);
    match s.get("tabs").and_then(|t| t.as_str()) {
        Some(k @ ("mill" | "plasma")) => {
            if let Some(r) = &tab_ring {
                tabs = tab_pieces(s, r, tab_r, k == "mill");
                tab_w = band_w;
            }
        }
        Some("laser") => {
            if let Some(r) = shape_outline(s) {
                tabs = tab_pieces(s, &r, 0.0, false);
            }
            tab_over = true;
        }
        _ => {}
    }
    // Plasma: Anfahrten aus dem Plan (mm)
    let leads = s.get("plasma").filter(|p| p.is_object()).map(|p| {
        let pt = |v: Option<&Value>| -> Option<[f64; 2]> {
            let a = v?.as_array()?;
            let (x, y) = (a.first()?.as_f64()?, a.get(1)?.as_f64()?);
            Some([x * MM_TO_PIXEL, y * MM_TO_PIXEL])
        };
        let seg = |a: [f64; 2], b: [f64; 2]| [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32];
        let mut l = Leads { col: p.get("color").and_then(|c| c.as_str()).map(css).unwrap_or([255, 64, 64, 255]), lines: vec![], outs: vec![], pierces: vec![], arrows: vec![], spot: pt(p.get("spot")) };
        for plan in p.get("plans").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
            let Some(st) = pt(plan.get("st")) else { continue };
            let lead = pt(plan.get("lead"));
            if let Some(a) = lead {
                l.lines.push(seg(a, st));
            }
            if let (Some(e), Some(o)) = (pt(plan.get("e")), pt(plan.get("out"))) {
                l.outs.push(seg(e, o));
            }
            l.pierces.push(lead.unwrap_or(st));
            if let Some(b) = pt(plan.get("p1")) {
                l.arrows.push((st, b));
            }
        }
        if p.get("tooSmall").and_then(|t| t.as_bool()).unwrap_or(false) {
            too_big = true;
        }
        l
    });
    let mat = s.get("mat").and_then(|m| m.as_array()).filter(|a| a.len() == 2).map(|a| (a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32));
    Geo { mode, stroke, bbox, segs, band, band_w, band_col, pocket, lfill, too_big, style, used, outline, tabs, tab_w, tab_over, leads, mat }
}

/// Kontur einer Form für Haltestege (tabs.ts outline): Kreis oder geschlossene Polylinie mit mindestens 3 Punkten
fn shape_outline(s: &Value) -> Option<Vec<[f64; 2]>> {
    match s.get("type").and_then(|t| t.as_str()) {
        Some("circle") => Some(ring(num(s, "x"), num(s, "y"), num(s, "w").abs())),
        Some("polyline") if s.get("closed").map(|c| c.as_bool().unwrap_or(!c.is_null())).unwrap_or(false) => {
            let pts: Vec<[f64; 2]> = s.get("points")?.as_array()?.iter().map(|q| [num(q, "x"), num(q, "y")]).collect();
            (pts.len() >= 3).then_some(pts)
        }
        _ => None,
    }
}
/// Laufende Länge entlang des Rings (tabs.ts cumulative)
fn cumulative(ring: &[[f64; 2]]) -> Vec<f64> {
    let mut cum = vec![0.0];
    for i in 1..=ring.len() {
        let (a, b) = (ring[i - 1], ring[i % ring.len()]);
        cum.push(cum[i - 1] + hypot(b[0] - a[0], b[1] - a[1]));
    }
    cum
}
/// Punkt bei Länge s auf dem Ring (tabs.ts pointAt)
fn point_at(ring: &[[f64; 2]], cum: &[f64], s: f64) -> [f64; 2] {
    let l = cum[cum.len() - 1];
    let s = ((s % l) + l) % l;
    let mut i = 1;
    while i < cum.len() - 1 && cum[i] < s {
        i += 1;
    }
    let (a, b) = (ring[i - 1], ring[i % ring.len()]);
    let f = (s - cum[i - 1]) / (cum[i] - cum[i - 1]).max(1e-12);
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}
/// Nächste Stelle auf dem Ring: Länge und Abstand (tabs.ts project)
fn project(ring: &[[f64; 2]], cum: &[f64], p: [f64; 2]) -> (f64, f64) {
    let mut best = (0.0, f64::INFINITY);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let d = hypot(p[0] - (a[0] + dx * t), p[1] - (a[1] + dy * t));
        if d < best.1 {
            best = (cum[i] + l2.sqrt() * t, d);
        }
    }
    best
}
/// Haltestege als Züge auf dem Ring (toolView.ts drawTabs mit tabSettings/tabCenters aus tabs.ts): Länge tabLen (mm),
/// automatisch tabN gleichmäßig oder selbst gesetzt (tabPts, Anteile der Form-Kontur, auf den Ring projiziert).
/// Zu viele automatische Stege für die Länge: keine (der G-Code meldet das)
fn tab_pieces(s: &Value, ring: &[[f64; 2]], r_px: f64, need_height: bool) -> Vec<Vec<[f32; 2]>> {
    let n = |k: &str| s.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))).filter(|v| v.is_finite()).unwrap_or(0.0);
    let (len, h) = (n("tabLen"), n("tabH"));
    if len <= 0.0 || (need_height && h <= 0.0) || ring.len() < 3 {
        return vec![];
    }
    let manual = s.get("tabMode").and_then(|m| m.as_str()) == Some("manual");
    let pts: Vec<f64> = s.get("tabPts").and_then(|p| p.as_array()).map(|a| a.iter().filter_map(|f| f.as_f64()).collect()).unwrap_or_default();
    let count = n("tabN").round();
    if (manual && pts.is_empty()) || (!manual && count <= 0.0) {
        return vec![];
    }
    let cum = cumulative(ring);
    let total = cum[cum.len() - 1];
    let centers: Vec<f64> = if manual {
        let Some(world) = shape_outline(s) else { return vec![] };
        let wcum = cumulative(&world);
        pts.iter()
            .filter_map(|&f| {
                let w = point_at(&world, &wcum, f * wcum[wcum.len() - 1]);
                let (at, d) = project(ring, &cum, w);
                (d <= r_px * 1.5 + 2.0).then_some(at)
            })
            .collect()
    } else {
        (0..count as usize).map(|k| (k as f64 + 0.5) / count * total).collect()
    };
    let lp = len * MM_TO_PIXEL;
    if !manual && total / (centers.len().max(1) as f64) < 3.0 * (lp / 2.0 + r_px) {
        return vec![];
    }
    centers
        .iter()
        .map(|c| (0..=6).map(|j| point_at(ring, &cum, c - lp / 2.0 + lp * j as f64 / 6.0)).map(|p| [p[0] as f32, p[1] as f32]).collect())
        .collect()
}
fn red_cross() -> Rgba {
    [0xff, 0x4d, 0x4d, 0xff]
}
fn hypot(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

/// Linienstücke für die Grafikkarte: Lage (x0, y0, x1, y1, Breite) und Farbe
#[derive(Default)]
struct Batch {
    geo: Vec<f32>,
    col: Vec<u8>,
    /// nur bei Ebenen mit Strichel: Weg bis zum Anfang des Stücks (Welt-Pixel), Strich, Lücke (CSS-Pixel)
    dash: Vec<f32>,
}
impl Batch {
    fn line(&mut self, s: Seg, w: f32, c: Rgba) {
        self.geo.extend_from_slice(&[s[0], s[1], s[2], s[3], w]);
        self.col.extend_from_slice(&c);
    }
    /// Stück mit Strichel-Muster (on = 0: durchgehend)
    fn dline(&mut self, s: Seg, w: f32, c: Rgba, d0: f32, on: f32, off: f32) {
        self.line(s, w, c);
        self.dash.extend_from_slice(&[d0, on, off]);
    }
    fn len(&self) -> i32 {
        (self.col.len() / 4) as i32
    }
}

struct Layer {
    vao: WebGlVertexArrayObject,
    geo: WebGlBuffer,
    col: WebGlBuffer,
    /// Strichel je Stück (nur Ebenen, die es brauchen; sonst gilt 0 = durchgehend)
    dash: Option<WebGlBuffer>,
    n: i32,
    /// je Form (in Zeichen-Reihenfolge): erstes Stück und Anzahl
    ranges: Vec<(i32, i32)>,
}

/// Eine Fläche: Fächer je Umriss (Anfang, Anzahl Ecken), Deckel (4 Ecken ab Anfang), Farbe, Umriss-Box
struct FillItem {
    fans: Vec<(i32, i32)>,
    cover: i32,
    col: Rgba,
    bbox: [f64; 4],
    /// erst nach der Fräserbreite (Sperrzonen liegen wie im Fenster über den Streifen)
    late: bool,
}

#[wasm_bindgen]
pub struct View2d {
    gl: GL,
    line: WebGlProgram,
    fill: WebGlProgram,
    u_line: [WebGlUniformLocation; 4],
    u_hard: WebGlUniformLocation,
    u_fill: [WebGlUniformLocation; 5],
    levels: Vec<Layer>,
    bands: Layer,
    grid: Layer,
    fill_vao: WebGlVertexArrayObject,
    fill_buf: WebGlBuffer,
    fills: Vec<FillItem>,
    /// Formen nach Kennung; order = Zeichen-Reihenfolge
    geos: HashMap<String, Geo>,
    order: Vec<String>,
    bbox_all: [f64; 4],
    selected: HashSet<String>,
    light: bool,
    bg: Rgba,
    bed: Rgba,
    grid_minor: Rgba,
    grid_major: Rgba,
    label: Rgba,
    text: WebGlProgram,
    /// u_canvas, u_col, u_tex
    u_text: [WebGlUniformLocation; 3],
    text_vao: WebGlVertexArrayObject,
    text_buf: WebGlBuffer,
    atlas: WebGlTexture,
    /// Vorschub je Zeichen (Bildschirm-Pixel), Zellbreite und Breite des Bildes
    glyph_adv: f64,
    cell_w: f64,
    atlas_w: f64,
    /// Bildschirm-Faktor, für den das Zeichen-Bild gemalt ist (Retina: 2 – sonst werden die Zahlen unscharf)
    atlas_k: f64,
    u_dpr: WebGlUniformLocation,
    /// Lage der Eingänge a_p0, a_p1, a_w, a_col, a_dash im Linien-Programm
    locs: [u32; 5],
    /// Sperrzonen, Skizzen und „Werkzeug zu groß“ (gestrichelt), roter Schein auf verbrauchter Fläche
    dashed: Layer,
    glow: Layer,
    /// Haltestege unter bzw. (Laser) über den Linien, Plasma-Anfahrten
    tabs_under: Layer,
    tabs_over: Layer,
    leads: Layer,
    /// Materialansicht: Linien (Brandfarbe, Schnittfuge) und darüber die Auswahl grün gestrichelt
    mat_lines: Layer,
    /// Flächen in Bildschirm-Pixeln, die jedes Bild neu entstehen (Einstiche, Pfeile)
    mark_vao: WebGlVertexArrayObject,
    mark_buf: WebGlBuffer,
    /// Maschinen-Fadenkreuz (mm), wie drawCrosshair in render.ts
    cross: Option<(f64, f64)>,
    /// nur die Zeichnung, durchsichtig (Bild auf dem Block im 3D-Entwurf): ohne Grund, Bett, Raster, Rand, Lineal,
    /// Kamerabild und weitere Betten – wie drawEverything(…, bare) in render.ts
    bare: bool,
    /// gestrichelte Linien, die jedes Bild neu entstehen (Plattenumriss …)
    ovl: Layer,
    /// Bilder in Welt-Lage: Programm (u_canvas, u_scale, u_off, u_bedh, u_tex, u_col), Ecken, weißes 1×1-Bild
    tex: WebGlProgram,
    u_tex: [WebGlUniformLocation; 6],
    tex_vao: WebGlVertexArrayObject,
    tex_buf: WebGlBuffer,
    white: WebGlTexture,
    stock: Option<(StockInfo, Option<WebGlTexture>)>,
    /// Spannplatz, Werkzeug-Reihe, Werkzeug-Marken (deco.rs)
    deco: deco::DecoState,
    /// Bild-Formen und Kamerabild (images.rs)
    images: images::ImageState,
    /// weitere Betten blass daneben (beds.rs)
    beds: beds::BedState,
    /// Überlagerung (overlay.rs): Hilfsbild für durchscheinende Striche; Größe und Faktor des letzten Bildes
    overlay: overlay::OvlState,
    ovl_frame: Option<(f64, f64, f64)>,
    /// gezeichnete Linienstücke und Zeichen-Aufrufe im letzten Bild (zum Messen)
    last: (i32, i32),
}

fn shader(gl: &GL, kind: u32, src: &str) -> Result<web_sys::WebGlShader, JsValue> {
    let s = gl.create_shader(kind).ok_or("shader")?;
    gl.shader_source(&s, src);
    gl.compile_shader(&s);
    if !gl.get_shader_parameter(&s, GL::COMPILE_STATUS).as_bool().unwrap_or(false) {
        return Err(gl.get_shader_info_log(&s).unwrap_or_default().into());
    }
    Ok(s)
}
fn program(gl: &GL, vs: &str, fs: &str) -> Result<WebGlProgram, JsValue> {
    let prog = gl.create_program().ok_or("program")?;
    gl.attach_shader(&prog, &shader(gl, GL::VERTEX_SHADER, vs)?);
    gl.attach_shader(&prog, &shader(gl, GL::FRAGMENT_SHADER, fs)?);
    gl.link_program(&prog);
    if !gl.get_program_parameter(&prog, GL::LINK_STATUS).as_bool().unwrap_or(false) {
        return Err(gl.get_program_info_log(&prog).unwrap_or_default().into());
    }
    Ok(prog)
}

fn layer(gl: &GL, prog: &WebGlProgram) -> Result<Layer, JsValue> {
    layer_with(gl, prog, false)
}
fn layer_with(gl: &GL, prog: &WebGlProgram, dashed: bool) -> Result<Layer, JsValue> {
    let vao = gl.create_vertex_array().ok_or("vao")?;
    let geo = gl.create_buffer().ok_or("buffer")?;
    let col = gl.create_buffer().ok_or("buffer")?;
    gl.bind_vertex_array(Some(&vao));
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&geo));
    for (name, size, off) in [("a_p0", 2, 0), ("a_p1", 2, 8), ("a_w", 1, 16)] {
        let loc = gl.get_attrib_location(prog, name) as u32;
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_with_i32(loc, size, GL::FLOAT, false, 20, off);
        gl.vertex_attrib_divisor(loc, 1);
    }
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&col));
    let loc = gl.get_attrib_location(prog, "a_col") as u32;
    gl.enable_vertex_attrib_array(loc);
    gl.vertex_attrib_pointer_with_i32(loc, 4, GL::UNSIGNED_BYTE, true, 4, 0);
    gl.vertex_attrib_divisor(loc, 1);
    let dash = if dashed {
        let b = gl.create_buffer().ok_or("buffer")?;
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&b));
        let loc = gl.get_attrib_location(prog, "a_dash") as u32;
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_with_i32(loc, 3, GL::FLOAT, false, 12, 0);
        gl.vertex_attrib_divisor(loc, 1);
        Some(b)
    } else {
        None
    };
    gl.bind_vertex_array(None);
    Ok(Layer { vao, geo, col, dash, n: 0, ranges: vec![] })
}

fn upload(gl: &GL, l: &mut Layer, b: &Batch, usage: u32) {
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&l.geo));
    // SAFETY: die Ansicht lebt nur bis zum nächsten Speicher-Wachstum; buffer_data kopiert sofort
    unsafe { gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &js_sys::Float32Array::view(&b.geo), usage) };
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&l.col));
    unsafe { gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &js_sys::Uint8Array::view(&b.col), usage) };
    if let Some(d) = &l.dash {
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(d));
        unsafe { gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &js_sys::Float32Array::view(&b.dash), usage) };
    }
    l.n = b.len();
}

/// Ebene zeichnen: alles in einem Aufruf, oder nur die sichtbaren Formen (zusammenhängende Läufe, je Lauf die Zeiger
/// auf seinen Anfang). Antwort: Linienstücke, Aufrufe
fn draw_layer(gl: &GL, locs: &[u32; 5], lay: &Layer, vis: Option<&[bool]>) -> (i32, i32) {
    gl.bind_vertex_array(Some(&lay.vao));
    let Some(vis) = vis else {
        gl.draw_arrays_instanced(GL::TRIANGLE_STRIP, 0, 4, lay.n);
        gl.bind_vertex_array(None);
        return (lay.n, 1);
    };
    let point = |start: i32| {
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&lay.geo));
        for (k, (size, off)) in [(2, 0), (2, 8), (1, 16)].into_iter().enumerate() {
            gl.vertex_attrib_pointer_with_i32(locs[k], size, GL::FLOAT, false, 20, off + start * 20);
        }
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&lay.col));
        gl.vertex_attrib_pointer_with_i32(locs[3], 4, GL::UNSIGNED_BYTE, true, 4, start * 4);
        if let Some(d) = &lay.dash {
            gl.bind_buffer(GL::ARRAY_BUFFER, Some(d));
            gl.vertex_attrib_pointer_with_i32(locs[4], 3, GL::FLOAT, false, 12, start * 12);
        }
    };
    let (mut segs, mut calls) = (0, 0);
    let mut flush = |r: (i32, i32)| {
        if r.1 > 0 {
            point(r.0);
            gl.draw_arrays_instanced(GL::TRIANGLE_STRIP, 0, 4, r.1);
            segs += r.1;
            calls += 1;
        }
    };
    let mut run: Option<(i32, i32)> = None;
    for (k, &(start, n)) in lay.ranges.iter().enumerate() {
        let v = n > 0 && vis.get(k).copied().unwrap_or(false);
        match (v, run) {
            (true, Some((s, c))) if s + c == start => run = Some((s, c + n)),
            (true, prev) => {
                if let Some(p) = prev {
                    flush(p);
                }
                run = Some((start, n));
            }
            (false, Some(p)) => {
                flush(p);
                run = None;
            }
            (false, None) => {}
        }
    }
    if let Some(p) = run {
        flush(p);
    }
    point(0); // Zeiger wieder auf den Anfang
    gl.bind_vertex_array(None);
    (segs, calls)
}

/// Zeichen-Bild der Lineal-Zahlen: jedes Zeichen in eine eigene Zelle, mit der Schrift des Fensters (das Bild malt der
/// Browser, Rust lädt es auf die Grafikkarte). Antwort: Bild, Vorschub, Zellbreite, Bildbreite
fn glyph_atlas(gl: &GL, k: f64) -> Result<(WebGlTexture, f64, f64, f64), JsValue> {
    let font = format!("{}px monospace", LABEL_PX * k);
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("document")?;
    let cv: HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    let probe: web_sys::CanvasRenderingContext2d = cv.get_context("2d")?.ok_or("2d")?.dyn_into()?;
    probe.set_font(&font);
    let adv = probe.measure_text("0")?.width();
    let cell_w = adv.ceil() + 2.0 * k.ceil();
    let n = GLYPHS.chars().count() as f64;
    cv.set_width((cell_w * n) as u32);
    cv.set_height((CELL_H * k).ceil() as u32);
    // nach dem Ändern der Größe ist der Zeichen-Zustand zurückgesetzt
    let ctx: web_sys::CanvasRenderingContext2d = cv.get_context("2d")?.ok_or("2d")?.dyn_into()?;
    ctx.set_font(&font);
    ctx.set_fill_style_str("#ffffff");
    ctx.set_text_align("left");
    ctx.set_text_baseline("alphabetic");
    for (i, ch) in GLYPHS.chars().enumerate() {
        ctx.fill_text(&ch.to_string(), i as f64 * cell_w + k.ceil(), (CELL_BASE * k).round())?;
    }
    let tex = gl.create_texture().ok_or("texture")?;
    gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
    gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
    gl.tex_image_2d_with_u32_and_u32_and_html_canvas_element(GL::TEXTURE_2D, 0, GL::RGBA as i32, GL::RGBA, GL::UNSIGNED_BYTE, &cv)?;
    for (k, v) in [(GL::TEXTURE_MIN_FILTER, GL::NEAREST), (GL::TEXTURE_MAG_FILTER, GL::NEAREST), (GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE), (GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE)] {
        gl.tex_parameteri(GL::TEXTURE_2D, k, v as i32);
    }
    gl.bind_texture(GL::TEXTURE_2D, None);
    Ok((tex, adv, cell_w, cell_w * n))
}

/// Bild aus RGBA-Bildpunkten (nicht vormultipliziert), ohne Glätten (jede Zelle scharf wie im Fenster)
fn image_texture(gl: &GL, w: u32, h: u32, rgba: &[u8]) -> Result<WebGlTexture, JsValue> {
    let tex = gl.create_texture().ok_or("texture")?;
    gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
    gl.pixel_storei(GL::UNPACK_ALIGNMENT, 1);
    gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
    gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(GL::TEXTURE_2D, 0, GL::RGBA as i32, w as i32, h as i32, 0, GL::RGBA, GL::UNSIGNED_BYTE, Some(rgba))?;
    for (k, v) in [(GL::TEXTURE_MIN_FILTER, GL::NEAREST), (GL::TEXTURE_MAG_FILTER, GL::NEAREST), (GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE), (GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE)] {
        gl.tex_parameteri(GL::TEXTURE_2D, k, v as i32);
    }
    gl.bind_texture(GL::TEXTURE_2D, None);
    Ok(tex)
}

/// Ein Text als Rechtecke aus dem Zeichen-Bild; x = linke Kante, y = Grundlinie (Bildschirm-Pixel)
fn push_text(out: &mut Vec<f32>, s: &str, x: f64, y: f64, adv: f64, cell_w: f64, atlas_w: f64, k: f64) {
    for (j, ch) in s.chars().enumerate() {
        let Some(i) = GLYPHS.find(ch) else { continue };
        // ganze Pixel: das Bild wird 1:1 übernommen (scharf wie Text im Fenster)
        let l = (x + j as f64 * adv - k.ceil()).round();
        let t = (y - (CELL_BASE * k).round()).round();
        let (u0, u1) = ((i as f64 * cell_w) / atlas_w, ((i as f64 + 1.0) * cell_w) / atlas_w);
        let (r, b) = (l + cell_w, t + (CELL_H * k).ceil());
        for (px, py, u, v) in [(l, t, u0, 0.0), (r, t, u1, 0.0), (l, b, u0, 1.0), (l, b, u0, 1.0), (r, t, u1, 0.0), (r, b, u1, 1.0)] {
            out.extend_from_slice(&[px as f32, py as f32, u as f32, v as f32]);
        }
    }
}

#[wasm_bindgen]
impl View2d {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement) -> Result<View2d, JsValue> {
        let opts = js_sys::Object::new();
        js_sys::Reflect::set(&opts, &"stencil".into(), &true.into())?;
        let gl: GL = canvas.get_context_with_context_options("webgl2", &opts)?.ok_or("no WebGL2")?.dyn_into()?;
        let line = program(&gl, LINE_VS, LINE_FS)?;
        let fill = program(&gl, FILL_VS, FILL_FS)?;
        let uni = |p: &WebGlProgram, n: &str| gl.get_uniform_location(p, n).ok_or_else(|| JsValue::from_str(n));
        let u_line = [uni(&line, "u_canvas")?, uni(&line, "u_scale")?, uni(&line, "u_off")?, uni(&line, "u_bedh")?];
        let u_hard = uni(&line, "u_hard")?;
        let u_dpr = uni(&line, "u_dpr")?;
        let u_fill = [uni(&fill, "u_canvas")?, uni(&fill, "u_scale")?, uni(&fill, "u_off")?, uni(&fill, "u_bedh")?, uni(&fill, "u_col")?];
        let levels = (0..TOL.len()).map(|_| layer(&gl, &line)).collect::<Result<Vec<_>, _>>()?;
        let bands = layer(&gl, &line)?;
        let grid = layer(&gl, &line)?;
        let dashed = layer_with(&gl, &line, true)?;
        let ovl = layer_with(&gl, &line, true)?;
        let tabs_under = layer_with(&gl, &line, true)?;
        let tabs_over = layer_with(&gl, &line, true)?;
        let leads = layer_with(&gl, &line, true)?;
        let mat_lines = layer_with(&gl, &line, true)?;
        let mark_vao = gl.create_vertex_array().ok_or("vao")?;
        let mark_buf = gl.create_buffer().ok_or("buffer")?;
        gl.bind_vertex_array(Some(&mark_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&mark_buf));
        let loc = gl.get_attrib_location(&fill, "a_pos") as u32;
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_with_i32(loc, 2, GL::FLOAT, false, 8, 0);
        gl.bind_vertex_array(None);
        let tex = program(&gl, TEX_VS, TEX_FS)?;
        let u_tex = [uni(&tex, "u_canvas")?, uni(&tex, "u_scale")?, uni(&tex, "u_off")?, uni(&tex, "u_bedh")?, uni(&tex, "u_tex")?, uni(&tex, "u_col")?];
        let tex_vao = gl.create_vertex_array().ok_or("vao")?;
        let tex_buf = gl.create_buffer().ok_or("buffer")?;
        gl.bind_vertex_array(Some(&tex_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&tex_buf));
        let loc = gl.get_attrib_location(&tex, "a_pv") as u32;
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_with_i32(loc, 4, GL::FLOAT, false, 16, 0);
        gl.bind_vertex_array(None);
        let white = image_texture(&gl, 1, 1, &[255, 255, 255, 255])?;
        let glow = layer(&gl, &line)?;
        let locs = ["a_p0", "a_p1", "a_w", "a_col", "a_dash"].map(|n| gl.get_attrib_location(&line, n) as u32);
        let fill_vao = gl.create_vertex_array().ok_or("vao")?;
        let fill_buf = gl.create_buffer().ok_or("buffer")?;
        gl.bind_vertex_array(Some(&fill_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&fill_buf));
        let loc = gl.get_attrib_location(&fill, "a_pos") as u32;
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_with_i32(loc, 2, GL::FLOAT, false, 8, 0);
        gl.bind_vertex_array(None);
        // Lineal-Zahlen: Programm und Zeichen-Bild
        let text = program(&gl, TEXT_VS, TEXT_FS)?;
        let u_text = [uni(&text, "u_canvas")?, uni(&text, "u_col")?, uni(&text, "u_tex")?];
        let text_vao = gl.create_vertex_array().ok_or("vao")?;
        let text_buf = gl.create_buffer().ok_or("buffer")?;
        gl.bind_vertex_array(Some(&text_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&text_buf));
        let loc = gl.get_attrib_location(&text, "a_pv") as u32;
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_with_i32(loc, 4, GL::FLOAT, false, 16, 0);
        gl.bind_vertex_array(None);
        let (atlas, glyph_adv, cell_w, atlas_w) = glyph_atlas(&gl, 1.0)?;
        let beds = beds::BedState::new(&gl, &line)?;
        Ok(View2d {
            gl, line, fill, u_line, u_hard, u_fill, levels, bands, grid, fill_vao, fill_buf, fills: vec![], locs, dashed, glow, tabs_under, tabs_over, leads, mat_lines, mark_vao, mark_buf, cross: None, bare: false, ovl, tex, u_tex, tex_vao, tex_buf, white, stock: None, deco: deco::DecoState::new(), images: images::ImageState::new(), beds, overlay: Default::default(), ovl_frame: None,
            geos: HashMap::new(), order: vec![], bbox_all: [0.0; 4], selected: HashSet::new(), light: false,
            bg: css("#1b1d22"), bed: css("#23262d"), grid_minor: css("#2a2e36"), grid_major: css("#363b45"), last: (0, 0),
            label: css("#6d6d7c"), text, u_text, text_vao, text_buf, atlas, glyph_adv, cell_w, atlas_w, atlas_k: 1.0, u_dpr,
        })
    }

    /// Farben des Themas (canvasColors in theme.ts): {"bg","bed","gridMinor","gridMajor","label"} und hell/dunkel
    pub fn set_theme(&mut self, json: &str, light: bool) {
        let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
        let c = |k: &str, d: Rgba| v.get(k).and_then(|x| x.as_str()).map(css).unwrap_or(d);
        self.bg = c("bg", self.bg);
        self.bed = c("bed", self.bed);
        self.grid_minor = c("gridMinor", self.grid_minor);
        self.grid_major = c("gridMajor", self.grid_major);
        self.label = c("label", self.label);
        if self.light != light {
            self.light = light;
            self.rebuild();
        }
    }

    /// Formen abgleichen: `changed` = Formen (JSON wie state.shapes, dazu band {d, color}, stroke, fill {group, color}),
    /// die neu oder geändert sind; `order` = alle Kennungen, die gezeichnet werden, in ihrer Reihenfolge (fehlende fallen
    /// weg). Antwort: Linienstücke (feinste Stufe)
    pub fn sync(&mut self, changed: &str, order: &str) -> Result<u32, JsValue> {
        let list: Vec<Value> = serde_json::from_str(changed).map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.order = serde_json::from_str(order).map_err(|e| JsValue::from_str(&e.to_string()))?;
        for s in &list {
            let id = s.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            self.geos.insert(id, geo_of(s));
        }
        let keep: HashSet<&String> = self.order.iter().collect();
        self.geos.retain(|k, _| keep.contains(k));
        self.rebuild();
        Ok(self.levels[0].n as u32)
    }

    /// Formen nur zerlegen und merken, ohne neu aufzubauen (große Zeichnungen in Häppchen; danach sync mit "[]")
    pub fn add(&mut self, changed: &str) -> Result<u32, JsValue> {
        let list: Vec<Value> = serde_json::from_str(changed).map_err(|e| JsValue::from_str(&e.to_string()))?;
        for s in &list {
            let id = s.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            self.geos.insert(id, geo_of(s));
        }
        Ok(list.len() as u32)
    }

    /// Ausgewählte Formen (JSON-Liste der Kennungen)
    pub fn set_selected(&mut self, json: &str) {
        self.selected = serde_json::from_str::<Vec<String>>(json).unwrap_or_default().into_iter().collect();
        self.rebuild();
    }

    /// Kennungen der Formen, in die das Werkzeug nicht passt (JSON-Liste)
    pub fn too_big(&self) -> String {
        let ids: Vec<&String> = self.order.iter().filter(|id| self.geos.get(*id).map(|g| g.too_big).unwrap_or(false)).collect();
        serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into())
    }

    /// Material-Platte (stock.ts usedImage/drawStock): Lage in mm und die verbrauchten Zellen (1 = verbraucht, Zeile 0 =
    /// unten). Schraffur wie im Fenster: Streifen (Spalte + Zeile) % 8 < 3 kräftiger
    pub fn set_stock(&mut self, info: &str, used: &[u8]) -> Result<(), JsValue> {
        let st: StockInfo = serde_json::from_str(info).map_err(|e| JsValue::from_str(&e.to_string()))?;
        if let Some((_, Some(t))) = self.stock.take() {
            self.gl.delete_texture(Some(&t));
        }
        let (cols, rows) = (st.cols as usize, st.rows as usize);
        let tex = if st.used && cols > 0 && rows > 0 && used.len() >= cols * rows {
            let mut px = vec![0u8; cols * rows * 4];
            for r in 0..rows {
                for c in 0..cols {
                    if used[r * cols + c] == 0 {
                        continue;
                    }
                    let o = (r * cols + c) * 4;
                    px[o..o + 4].copy_from_slice(&[255, 90, 60, if (c + r) % 8 < 3 { 120 } else { 50 }]);
                }
            }
            Some(image_texture(&self.gl, st.cols, st.rows, &px)?)
        } else {
            None
        };
        self.stock = Some((st, tex));
        Ok(())
    }

    /// Spannplatz, Werkzeug-Reihe und Werkzeug-Marken (JSON, siehe deco.rs)
    pub fn set_deco(&mut self, json: &str) -> Result<(), JsValue> {
        self.set_deco_json(json)
    }

    /// Bild-Formen dieses Bildes (JSON, siehe images.rs)
    pub fn set_images(&mut self, json: &str) -> Result<(), JsValue> {
        self.set_images_json(json)
    }

    /// Ist das Bild mit diesem Schlüssel schon auf der Grafikkarte?
    pub fn has_image(&self, key: u32) -> bool {
        self.has_image_key(key)
    }

    /// fertig gerastertes Bild einer Bild-Form hochladen
    pub fn put_image(&mut self, key: u32, canvas: &HtmlCanvasElement) -> Result<(), JsValue> {
        self.put_image_canvas(key, canvas)
    }

    /// Materialansicht: Schlüssel des Materials und seine Kachel (200 mm, wiederholt); leerer Schlüssel = aus
    pub fn set_material(&mut self, key: &str, tile: Option<HtmlCanvasElement>) -> Result<(), JsValue> {
        self.set_material_tile(key, tile.as_ref())
    }

    /// Kamerabild unter der Zeichnung (None = aus), Deckkraft 0…1
    pub fn set_camera(&mut self, canvas: Option<HtmlCanvasElement>, opacity: f64) -> Result<(), JsValue> {
        self.set_camera_canvas(canvas.as_ref(), opacity)
    }

    /// Maschinen-Fadenkreuz in mm (NaN = keins)
    /// Weitere Betten (otherBedsLook in beds.ts als JSON; leer = nur ein Bett)
    pub fn set_beds(&mut self, json: &str) -> Result<(), JsValue> {
        self.set_beds_json(json)
    }

    /// Überlagerung über das eben gezeichnete Bild (overlayRec.ts): Zahlenfolge der Zeichen-Befehle, Texte getrennt durch \u{1}
    pub fn overlay(&mut self, nums: &[f64], strs: &str) {
        self.draw_overlay(nums, strs);
    }

    /// Nur eine Aufnahme malen (Simulation: Raster, Achsen, Werkzeug, Messen – overlayRec.ts) auf eine eigene Fläche.
    /// width/height: Bildpunkte; dpr: Bildschirm-Faktor; bg: Hintergrund als CSS-Farbe, leer = durchsichtig
    pub fn paint(&mut self, width: u32, height: u32, dpr: f64, bg: &str, nums: &[f64], strs: &str) {
        let k = if dpr.is_finite() && dpr >= 0.5 { dpr.min(4.0) } else { 1.0 };
        self.ovl_frame = Some((width as f64, height as f64, k));
        // Texte als Bildchen: im Faktor dieser Fläche (sonst setzt ihn erst draw)
        self.sprite_k(k);
        let gl = self.gl.clone();
        gl.viewport(0, 0, width as i32, height as i32);
        gl.disable(GL::SCISSOR_TEST);
        gl.disable(GL::STENCIL_TEST);
        let (r, g, b, a) = if bg.is_empty() { (0.0, 0.0, 0.0, 0.0) } else { overlay::rgba_f(css(bg), 1.0) };
        // durchsichtige Fläche: Farbe vormultipliziert wie die Mischung (ONE, ONE_MINUS_SRC_ALPHA)
        gl.clear_color(r * a, g * a, b * a, a);
        gl.clear_stencil(0);
        gl.stencil_mask(0xff);
        gl.clear(GL::COLOR_BUFFER_BIT | GL::STENCIL_BUFFER_BIT);
        self.draw_overlay(nums, strs);
    }

    pub fn set_crosshair(&mut self, x: f64, y: f64) {
        self.cross = Some((x, y));
    }

    /// Nur die Zeichnung malen (durchsichtig, ohne Bett, Raster und Lineal) – für das Bild auf dem Block im 3D-Entwurf
    pub fn set_bare(&mut self, on: bool) {
        self.bare = on;
    }

    /// Linienstücke und Zeichen-Aufrufe im letzten Bild
    pub fn last_stats(&self) -> Vec<i32> {
        vec![self.last.0, self.last.1]
    }

    fn rebuild(&mut self) {
        let sel_col = css(if self.light { "#12924f" } else { "#34d17b" });
        let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for lvl in 0..TOL.len() {
            let mut b = Batch::default();
            let mut ranges = Vec::with_capacity(self.order.len());
            for id in &self.order {
                let start = b.len();
                if let Some(g) = self.geos.get(id) {
                    let (c, w) = if self.selected.contains(id) { (sel_col, 2.2) } else { (g.stroke.unwrap_or_else(|| mode_color(&g.mode, self.light)), 1.5) };
                    if g.style == Style::Normal && g.mat.is_none() {
                        for s in &g.segs[lvl] {
                            b.line(*s, w, c);
                        }
                    }
                    if lvl == 0 && g.bbox[0].is_finite() {
                        bb = [bb[0].min(g.bbox[0]), bb[1].min(g.bbox[1]), bb[2].max(g.bbox[2]), bb[3].max(g.bbox[3])];
                    }
                }
                ranges.push((start, b.len() - start));
            }
            upload(&self.gl, &mut self.levels[lvl], &b, GL::STATIC_DRAW);
            self.levels[lvl].ranges = ranges;
        }
        self.bbox_all = bb;
        // Materialansicht (drawMaterialShapes): Linien in Welt-Breite mit Mindestbreite, Auswahl grün gestrichelt darüber
        let mut mb = Batch::default();
        for id in &self.order {
            if let Some(g) = self.geos.get(id) {
                if let Some((w, min)) = g.mat.filter(|m| m.0 > 0.0) {
                    let c = g.stroke.unwrap_or_else(|| mode_color(&g.mode, self.light));
                    for s in &g.segs[0] {
                        mb.dline(*s, -w, c, min, 0.0, 0.0);
                    }
                }
            }
        }
        let green = css("#34d17b");
        for id in &self.order {
            let Some(g) = self.geos.get(id).filter(|g| g.mat.is_some() && self.selected.contains(id)) else { continue };
            let (mut d, mut last) = (0.0f32, None);
            for s in &g.segs[0] {
                if last != Some([s[0], s[1]]) {
                    d = 0.0;
                }
                mb.dline(*s, 1.5, green, d, 5.0, 4.0);
                d += ((s[2] - s[0]).powi(2) + (s[3] - s[1]).powi(2)).sqrt();
                last = Some([s[2], s[3]]);
            }
        }
        upload(&self.gl, &mut self.mat_lines, &mb, GL::STATIC_DRAW);
        // Fräserbreite
        let mut b = Batch::default();
        let mut ranges = Vec::with_capacity(self.order.len());
        for id in &self.order {
            let start = b.len();
            if let Some(g) = self.geos.get(id) {
                for s in &g.band {
                    b.line(*s, -g.band_w, g.band_col);
                }
            }
            ranges.push((start, b.len() - start));
        }
        upload(&self.gl, &mut self.bands, &b, GL::STATIC_DRAW);
        self.bands.ranges = ranges;
        // gestrichelt (render.ts: Sperrzone, Skizze; toolView.ts markTooBig) und roter Schein (verbrauchte Fläche)
        let red = css("#ff4d4d");
        let (mut b, mut gb) = (Batch::default(), Batch::default());
        let (mut ranges, mut granges) = (Vec::with_capacity(self.order.len()), Vec::with_capacity(self.order.len()));
        for id in &self.order {
            let (start, gstart) = (b.len(), gb.len());
            if let Some(g) = self.geos.get(id) {
                let sel = self.selected.contains(id);
                let look = match g.style {
                    Style::Keep => Some(if sel { (sel_col, 2.2) } else { (red, 1.5) }).map(|(c, w)| (c, w, 6.0, 4.0)),
                    Style::Sketch => Some(if sel { (sel_col, 2.0) } else { (css("rgba(150,150,170,0.85)"), 1.2) }).map(|(c, w)| (c, w, 4.0, 4.0)),
                    Style::Normal if g.too_big => Some((red, 2.5, 6.0, 4.0)),
                    Style::Normal => None,
                };
                if let Some((c, w, on, off)) = look {
                    for path in &g.outline {
                        for (seg, d0) in path {
                            b.dline(*seg, w, c, *d0, on, off);
                        }
                    }
                }
                if g.used {
                    let glow = css("rgba(255,60,60,0.55)");
                    for s in &g.segs[0] {
                        gb.line(*s, 6.0, glow);
                    }
                }
            }
            ranges.push((start, b.len() - start));
            granges.push((gstart, gb.len() - gstart));
        }
        upload(&self.gl, &mut self.dashed, &b, GL::STATIC_DRAW);
        self.dashed.ranges = ranges;
        upload(&self.gl, &mut self.glow, &gb, GL::STATIC_DRAW);
        self.glow.ranges = granges;
        // Haltestege (gelb, flache Enden) und Plasma-Anfahrten (Linie, Ausfahrt gestrichelt)
        let tab_col = css("rgba(255,210,63,0.9)");
        let mut tb = [Batch::default(), Batch::default(), Batch::default()];
        let mut tr: [Vec<(i32, i32)>; 3] = Default::default();
        for id in &self.order {
            let starts = [tb[0].len(), tb[1].len(), tb[2].len()];
            if let Some(g) = self.geos.get(id) {
                let k = if g.tab_over { 1 } else { 0 };
                // Breite: Fräserbreite (Welt-Pixel), mindestens 5 Bildschirm-Pixel; Laser: 5 Bildschirm-Pixel
                let (w, minw) = if g.tab_w > 0.0 { (-g.tab_w, 5.0) } else { (5.0, 0.0) };
                for t in &g.tabs {
                    // doppelte Punkte weglassen; gerade Strecken zu einem Stück zusammenfassen
                    let mut p: Vec<[f32; 2]> = Vec::with_capacity(t.len());
                    for q in t {
                        if p.last().is_some_and(|l: &[f32; 2]| (l[0] - q[0]).abs() < 1e-4 && (l[1] - q[1]).abs() < 1e-4) {
                            continue;
                        }
                        if p.len() >= 2 {
                            let (a, b) = (p[p.len() - 2], p[p.len() - 1]);
                            let cr = (b[0] - a[0]) * (q[1] - b[1]) - (b[1] - a[1]) * (q[0] - b[0]);
                            let dt = (b[0] - a[0]) * (q[0] - b[0]) + (b[1] - a[1]) * (q[1] - b[1]);
                            if dt > 0.0 && cr.abs() <= 1e-4 * dt {
                                *p.last_mut().unwrap() = *q;
                                continue;
                            }
                        }
                        p.push(*q);
                    }
                    // alle Stücke mit flachen Enden (wie lineCap butt): runde Enden innen ragten bei kurzen Stücken über das
                    // Steg-Ende hinaus. Die Lücke am Knick schließt eine kleine Verlängerung (halbe Breite mal tan(Knick/2))
                    let hw = (g.tab_w * 0.5).max(0.0);
                    let dir = |a: [f32; 2], b: [f32; 2]| {
                        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                        let l = dx.hypot(dy).max(1e-6);
                        ([dx / l, dy / l], l)
                    };
                    let ext = |i: usize| -> f32 {
                        // Verlängerung am inneren Punkt i (zwischen Stück i-1 und i)
                        if i == 0 || i + 1 >= p.len() {
                            return 0.0;
                        }
                        let ((u, lu), (v, lv)) = (dir(p[i - 1], p[i]), dir(p[i], p[i + 1]));
                        let c = (u[0] * v[0] + u[1] * v[1]).clamp(-1.0, 1.0);
                        let half = c.acos() * 0.5;
                        (hw * half.tan()).min(lu.min(lv) * 0.5)
                    };
                    for j in 0..p.len().saturating_sub(1) {
                        let (d, _) = dir(p[j], p[j + 1]);
                        let (e0, e1) = (ext(j), ext(j + 1));
                        let a = [p[j][0] - d[0] * e0, p[j][1] - d[1] * e0];
                        let b = [p[j + 1][0] + d[0] * e1, p[j + 1][1] + d[1] * e1];
                        tb[k].dline([a[0], a[1], b[0], b[1]], w, tab_col, minw, 0.0, 3.0);
                    }
                }
                if let Some(l) = &g.leads {
                    for sg in &l.lines {
                        tb[2].dline(*sg, 1.5, l.col, 0.0, 0.0, 0.0);
                    }
                    for sg in &l.outs {
                        tb[2].dline(*sg, 1.5, l.col, 0.0, 4.0, 3.0);
                    }
                }
            }
            for k in 0..3 {
                tr[k].push((starts[k], tb[k].len() - starts[k]));
            }
        }
        let [t0, t1, t2] = tr;
        upload(&self.gl, &mut self.tabs_under, &tb[0], GL::STATIC_DRAW);
        self.tabs_under.ranges = t0;
        upload(&self.gl, &mut self.tabs_over, &tb[1], GL::STATIC_DRAW);
        self.tabs_over.ranges = t1;
        upload(&self.gl, &mut self.leads, &tb[2], GL::STATIC_DRAW);
        self.leads.ranges = t2;
        // Flächen: Taschen je Form, Laser-Füllung je Ebene
        let mut verts: Vec<f32> = vec![];
        let mut items: Vec<FillItem> = vec![];
        let mut add = |loops: &[&Loop], col: Rgba, verts: &mut Vec<f32>, late: bool| {
            let mut fans = vec![];
            let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for l in loops {
                if l.len() < 3 {
                    continue;
                }
                fans.push(((verts.len() / 2) as i32, l.len() as i32));
                for p in l.iter() {
                    verts.extend_from_slice(p);
                    bb = [bb[0].min(p[0] as f64), bb[1].min(p[1] as f64), bb[2].max(p[0] as f64), bb[3].max(p[1] as f64)];
                }
            }
            if fans.is_empty() || !bb[0].is_finite() {
                return;
            }
            let cover = (verts.len() / 2) as i32;
            let (x0, y0, x1, y1) = (bb[0] as f32, bb[1] as f32, bb[2] as f32, bb[3] as f32);
            verts.extend_from_slice(&[x0, y0, x1, y0, x0, y1, x1, y1]);
            items.push(FillItem { fans, cover, col, bbox: bb, late });
        };
        let mut groups: Vec<(String, Rgba, Vec<&Loop>)> = vec![];
        for id in &self.order {
            let Some(g) = self.geos.get(id) else { continue };
            if !g.pocket.is_empty() {
                add(&g.pocket.iter().collect::<Vec<_>>(), g.band_col, &mut verts, false);
            }
            // Sperrzone: leicht rot gefüllt
            if g.style == Style::Keep {
                let loops: Vec<Loop> = g
                    .outline
                    .iter()
                    .map(|p| p.iter().map(|(s, _)| [s[0], s[1]]).chain(p.last().map(|(s, _)| [s[2], s[3]])).collect())
                    .collect();
                add(&loops.iter().collect::<Vec<_>>(), css("rgba(255,60,60,0.14)"), &mut verts, true);
            }
            if let Some((grp, col, loops)) = &g.lfill {
                match groups.iter_mut().find(|e| &e.0 == grp) {
                    Some(e) => e.2.extend(loops.iter()),
                    None => groups.push((grp.clone(), *col, loops.iter().collect())),
                }
            }
        }
        for (_, col, loops) in &groups {
            add(loops, *col, &mut verts, false);
        }
        self.gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.fill_buf));
        unsafe { self.gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &js_sys::Float32Array::view(&verts), GL::STATIC_DRAW) };
        self.fills = items;
    }

    /// Ein Bild zeichnen. Verschiebung und Maßstab wie in render.ts; bed_w/bed_h in mm.
    /// finish: auf die Grafikkarte warten (nur zum Messen)
    #[allow(clippy::too_many_arguments)]
    /// Bild zeichnen. width/height: Bildpunkte der Fläche; Verschiebung und Zoom in CSS-Pixeln wie im Fenster; dpr:
    /// Bildschirm-Faktor (Retina 2 – Rust zeichnet dann in voller Auflösung); inch = Raster und Lineal in Zoll-Schritten
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, width: u32, height: u32, off_x: f64, off_y: f64, scale: f64, bed_w: f64, bed_h: f64, inch: bool, dpr: f64, finish: bool) {
        let k = if dpr.is_finite() && dpr >= 0.5 { dpr.min(4.0) } else { 1.0 };
        if k != self.atlas_k {
            if let Ok((tex, adv, cw, aw)) = glyph_atlas(&self.gl, k) {
                self.gl.delete_texture(Some(&self.atlas));
                (self.atlas, self.glyph_adv, self.cell_w, self.atlas_w, self.atlas_k) = (tex, adv, cw, aw, k);
            }
        }
        let css_scale = scale;
        let (scale, off_x, off_y) = (scale * k, off_x * k, off_y * k);
        // eigener Griff auf die Grafikkarte (kein Ausleihen von self: Spannplatz und Marken malen zwischendurch Bildchen)
        let gl = &self.gl.clone();
        let fr = deco::Frame { w: width as f64, h: height as f64, scale, ox: off_x, oy: off_y, bedh: bed_h * MM_TO_PIXEL, k };
        self.ovl_frame = Some((width as f64, height as f64, k));
        let bed_hpx = bed_h * MM_TO_PIXEL;
        let sx = |x: f64| x * scale + off_x;
        let sy = |y: f64| (bed_hpx - y) * scale + off_y;
        gl.viewport(0, 0, width as i32, height as i32);
        gl.disable(GL::SCISSOR_TEST);
        gl.disable(GL::STENCIL_TEST);
        let f = |c: Rgba| (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0);
        let bare = self.bare;
        let (r, g, b, _) = f(self.bg);
        if bare {
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
        } else {
            gl.clear_color(r, g, b, 1.0);
        }
        gl.clear_stencil(0);
        gl.stencil_mask(0xff);
        gl.clear(GL::COLOR_BUFFER_BIT | GL::STENCIL_BUFFER_BIT);
        // Bett: als Rechteck auf dem Bildschirm (Schere), Bildschirm-y nach unten, WebGL-y nach oben
        let (bx0, by0, bx1, by1) = (sx(0.0), sy(bed_hpx), sx(bed_w * MM_TO_PIXEL), sy(0.0));
        let (x0, x1) = (bx0.max(0.0).min(width as f64), bx1.max(0.0).min(width as f64));
        let (y0, y1) = (by0.max(0.0).min(height as f64), by1.max(0.0).min(height as f64));
        if !bare {
            gl.enable(GL::SCISSOR_TEST);
            gl.scissor(x0.floor() as i32, (height as f64 - y1).floor() as i32, (x1 - x0).ceil() as i32, (y1 - y0).ceil() as i32);
            let (r, g, b, _) = f(self.bed);
            gl.clear_color(r, g, b, 1.0);
            gl.clear(GL::COLOR_BUFFER_BIT);
        }

        // Raster: Abstand passt sich dem Zoom an (mm oder Zoll). Breite der Linien in Bildschirm-Pixeln
        let px_per_mm = scale * MM_TO_PIXEL;
        let (minor, major) = grid_steps(css_scale * MM_TO_PIXEL, inch);
        let vis_x0 = (-off_x / px_per_mm).max(0.0);
        let vis_x1 = ((width as f64 - off_x) / px_per_mm).min(bed_w);
        let vis_y1 = ((bed_hpx + off_y / scale) / MM_TO_PIXEL).min(bed_h);
        let vis_y0 = ((bed_hpx - (height as f64 - off_y) / scale) / MM_TO_PIXEL).max(0.0);
        let mut grid = Batch::default();
        for (step, c) in [(minor, self.grid_minor), (major, self.grid_major)] {
            let mut mm = (vis_x0 / step).ceil() * step;
            while mm <= vis_x1 + 1e-9 {
                let x = (mm * MM_TO_PIXEL) as f32;
                grid.line([x, 0.0, x, bed_hpx as f32], 1.0, c);
                mm += step;
            }
            let mut mm = (vis_y0 / step).ceil() * step;
            while mm <= vis_y1 + 1e-9 {
                let y = (mm * MM_TO_PIXEL) as f32;
                grid.line([0.0, y, (bed_w * MM_TO_PIXEL) as f32, y], 1.0, c);
                mm += step;
            }
        }
        let set_view = |u: &[WebGlUniformLocation]| {
            gl.uniform2f(Some(&u[0]), width as f32, height as f32);
            gl.uniform1f(Some(&u[1]), scale as f32);
            gl.uniform2f(Some(&u[2]), off_x as f32, off_y as f32);
            gl.uniform1f(Some(&u[3]), bed_hpx as f32);
        };
        let ak = self.atlas_k;
        gl.use_program(Some(&self.line));
        set_view(&self.u_line);
        gl.uniform1f(Some(&self.u_hard), 0.0);
        gl.uniform1f(Some(&self.u_dpr), k as f32);
        gl.enable(GL::BLEND);
        gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);
        let mat = self.images.material.is_some();
        if bare {
            // nur die Zeichnung: kein Raster, kein Kamerabild
        } else if mat {
            // Materialansicht: Oberfläche statt Raster, Kamerabild und Lineal
            self.draw_material_bed(&fr, bed_w);
            gl.use_program(Some(&self.line));
        } else {
            // Kamerabild unter dem Raster (wie im Fenster)
            if self.images.camera.is_some() {
                self.draw_camera(&fr, bed_w);
                gl.use_program(Some(&self.line));
            }
            upload(gl, &mut self.grid, &grid, GL::STREAM_DRAW);
            draw_layer(gl, &self.locs, &self.grid, None);
        }
        gl.disable(GL::SCISSOR_TEST);

        // Bett-Rand und Lineal (nicht in der Materialansicht)
        if !mat && !bare {
            // Bett-Rand
            let mut edge = Batch::default();
            let (w, h) = ((bed_w * MM_TO_PIXEL) as f32, bed_hpx as f32);
            let red = css("#ff4d4d");
            for s in [[0.0, 0.0, w, 0.0], [w, 0.0, w, h], [w, h, 0.0, h], [0.0, h, 0.0, 0.0]] {
                edge.line(s, 1.5, red);
            }
            upload(gl, &mut self.grid, &edge, GL::STREAM_DRAW);
            draw_layer(gl, &self.locs, &self.grid, None);

            // Lineal-Zahlen unten und links am Bett (wie render.ts: Mitte unter der Linie bzw. rechtsbündig daneben)
            let (unit, digits) = if inch { (25.4, 2) } else { (1.0, 1) };
            let (adv, cw, aw) = (self.glyph_adv, self.cell_w, self.atlas_w);
            let mut quads: Vec<f32> = Vec::new();
            let mut mm = (vis_x0 / major).ceil() * major;
            while mm <= vis_x1 + 1e-9 {
                let s = dlg::fix(mm / unit, digits);
                push_text(&mut quads, &s, sx(mm * MM_TO_PIXEL) - s.len() as f64 * adv / 2.0, by1 + 12.0 * k, adv, cw, aw, ak);
                mm += major;
            }
            let mut mm = (vis_y0 / major).ceil() * major;
            while mm <= vis_y1 + 1e-9 {
                let s = dlg::fix(mm / unit, digits);
                push_text(&mut quads, &s, bx0 - 4.0 * k - s.len() as f64 * adv, sy(mm * MM_TO_PIXEL) + 3.0 * k, adv, cw, aw, ak);
                mm += major;
            }
            if !quads.is_empty() {
                gl.use_program(Some(&self.text));
                gl.uniform2f(Some(&self.u_text[0]), width as f32, height as f32);
                let (r, g, b, a) = f(self.label);
                gl.uniform4f(Some(&self.u_text[1]), r, g, b, a);
                gl.active_texture(GL::TEXTURE0);
                gl.bind_texture(GL::TEXTURE_2D, Some(&self.atlas));
                gl.uniform1i(Some(&self.u_text[2]), 0);
                gl.bind_vertex_array(Some(&self.text_vao));
                gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.text_buf));
                // SAFETY: wie upload – buffer_data kopiert sofort
                unsafe { gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &js_sys::Float32Array::view(&quads), GL::STREAM_DRAW) };
                gl.draw_arrays(GL::TRIANGLES, 0, (quads.len() / 4) as i32);
                gl.bind_vertex_array(None);
                gl.bind_texture(GL::TEXTURE_2D, None);
            }
        }

        // weitere Betten blass daneben (wie im Fenster über dem Lineal, unter den Formen)
        let lvl = (0..TOL.len()).rev().find(|&i| TOL[i] * css_scale <= 0.5).unwrap_or(0);
        if !bare {
            self.draw_beds(&fr, lvl);
        }

        // Material-Platte: verbrauchte Fläche (Schraffur-Bild), eingetragenes Rohteil getönt, Umriss gestrichelt
        if let Some((st, img)) = self.stock.as_ref().filter(|_| !mat) {
            let quad = |x0: f64, y0: f64, x1: f64, y1: f64| -> [f32; 16] {
                let (a, b, c, d) = ((x0 * MM_TO_PIXEL) as f32, (y0 * MM_TO_PIXEL) as f32, (x1 * MM_TO_PIXEL) as f32, (y1 * MM_TO_PIXEL) as f32);
                [a, b, 0.0, 0.0, c, b, 1.0, 0.0, a, d, 0.0, 1.0, c, d, 1.0, 1.0]
            };
            let mut quads: Vec<(&WebGlTexture, [f32; 16], [f32; 4])> = vec![];
            if let Some(t) = img {
                quads.push((t, quad(st.x, st.y, st.x + st.cols as f64 * st.cell, st.y + st.rows as f64 * st.cell), [1.0; 4]));
            }
            if st.outline && st.own {
                quads.push((&self.white, quad(st.x, st.y, st.x + st.w, st.y + st.h), [1.0, 176.0 / 255.0, 32.0 / 255.0, 0.07]));
            }
            if !quads.is_empty() {
                gl.use_program(Some(&self.tex));
                set_view(&self.u_tex[..4]);
                gl.uniform1i(Some(&self.u_tex[4]), 0);
                gl.active_texture(GL::TEXTURE0);
                gl.bind_vertex_array(Some(&self.tex_vao));
                gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.tex_buf));
                for (t, q, c) in quads {
                    gl.bind_texture(GL::TEXTURE_2D, Some(t));
                    gl.uniform4f(Some(&self.u_tex[5]), c[0], c[1], c[2], c[3]);
                    // SAFETY: wie upload – buffer_data kopiert sofort
                    unsafe { gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &js_sys::Float32Array::view(&q), GL::STREAM_DRAW) };
                    gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
                }
                gl.bind_vertex_array(None);
                gl.bind_texture(GL::TEXTURE_2D, None);
            }
            if st.outline {
                let (a, b, c, d) = ((st.x * MM_TO_PIXEL) as f32, (st.y * MM_TO_PIXEL) as f32, ((st.x + st.w) * MM_TO_PIXEL) as f32, ((st.y + st.h) * MM_TO_PIXEL) as f32);
                // strokeRect beginnt oben links (Bildschirm) und läuft im Uhrzeigersinn: oben, rechts, unten, links
                let mut ob = Batch::default();
                let col = css("#ffb020");
                let mut dist = 0.0f32;
                for sg in [[a, d, c, d], [c, d, c, b], [c, b, a, b], [a, b, a, d]] {
                    ob.dline(sg, 1.5, col, dist, 8.0, 5.0);
                    dist += ((sg[2] - sg[0]).powi(2) + (sg[3] - sg[1]).powi(2)).sqrt();
                }
                gl.use_program(Some(&self.line));
                upload(gl, &mut self.ovl, &ob, GL::STREAM_DRAW);
                draw_layer(gl, &self.locs, &self.ovl, None);
            }
        }

        // Spannplatz und Werkzeug-Reihe (wie im Fenster nach der Platte, unter den Formen)
        self.draw_deco_under(&fr);
        // Bild-Formen (Bildgravur) unter allen Konturen
        self.draw_images(&fr);
        gl.use_program(Some(&self.line));
        set_view(&self.u_line);
        gl.uniform1f(Some(&self.u_hard), 0.0);

        // sichtbarer Ausschnitt (Welt-Pixel)
        let m = 40.0 / scale;
        let view = [-off_x / scale - m, bed_hpx - (height as f64 - off_y) / scale - m, (width as f64 - off_x) / scale + m, bed_hpx + off_y / scale + m];
        let inside = |b: &[f64; 4]| b[2] >= view[0] && b[0] <= view[2] && b[3] >= view[1] && b[1] <= view[3];
        let all = self.bbox_all;
        let whole = all[0] >= view[0] && all[2] <= view[2] && all[1] >= view[1] && all[3] <= view[3];
        let vis: Vec<bool> = if whole { vec![] } else { self.order.iter().map(|id| self.geos.get(id).map(|g| inside(&g.bbox)).unwrap_or(false)).collect() };
        let vis_ref = if whole { None } else { Some(vis.as_slice()) };

        // Flächen (gerade/ungerade über die Schablone): Fächer kippen das Bit, der Deckel färbt, wo es gesetzt ist
        gl.use_program(Some(&self.fill));
        set_view(&self.u_fill);
        gl.bind_vertex_array(Some(&self.fill_vao));
        gl.enable(GL::STENCIL_TEST);
        let fills = |late: bool| {
            gl.use_program(Some(&self.fill));
            gl.bind_vertex_array(Some(&self.fill_vao));
            for it in self.fills.iter().filter(|it| it.late == late) {
                if !inside(&it.bbox) {
                    continue;
                }
                gl.color_mask(false, false, false, false);
                gl.stencil_func(GL::ALWAYS, 0, 1);
                gl.stencil_op(GL::KEEP, GL::KEEP, GL::INVERT);
                gl.stencil_mask(1);
                for &(s, n) in &it.fans {
                    gl.draw_arrays(GL::TRIANGLE_FAN, s, n);
                }
                gl.color_mask(true, true, true, true);
                gl.stencil_func(GL::EQUAL, 1, 1);
                gl.stencil_op(GL::ZERO, GL::ZERO, GL::ZERO);
                let (r, g, b, a) = f(it.col);
                gl.uniform4f(Some(&self.u_fill[4]), r, g, b, a);
                gl.draw_arrays(GL::TRIANGLE_STRIP, it.cover, 4);
            }
            gl.bind_vertex_array(None);
        };
        fills(false);

        // Fräserbreite: jedes Pixel nur einmal (sonst werden Ecken und Überlappungen dunkler als im Fenster)
        gl.use_program(Some(&self.line));
        gl.stencil_mask(2);
        gl.stencil_func(GL::NOTEQUAL, 2, 2);
        gl.stencil_op(GL::KEEP, GL::KEEP, GL::REPLACE);
        gl.uniform1f(Some(&self.u_hard), 1.0);
        let (bs, bc) = if self.bands.n > 0 { draw_layer(gl, &self.locs, &self.bands, vis_ref) } else { (0, 0) };
        gl.uniform1f(Some(&self.u_hard), 0.0);
        gl.disable(GL::STENCIL_TEST);
        if self.tabs_under.n > 0 {
            draw_layer(gl, &self.locs, &self.tabs_under, vis_ref);
        }
        gl.enable(GL::STENCIL_TEST);
        gl.uniform1f(Some(&self.u_hard), 1.0);
        // roter Schein auf verbrauchter Fläche: ebenfalls jedes Pixel einmal (eigenes Bit der Schablone)
        if self.glow.n > 0 {
            gl.stencil_mask(4);
            gl.stencil_func(GL::NOTEQUAL, 4, 4);
            draw_layer(gl, &self.locs, &self.glow, vis_ref);
        }
        gl.uniform1f(Some(&self.u_hard), 0.0);
        // Sperrzonen: Fläche über den Streifen
        fills(true);
        gl.disable(GL::STENCIL_TEST);
        gl.stencil_mask(0xff);

        // Formen: gröbste Stufe, die auf dem Bildschirm noch gleich aussieht; nur Formen im Bild
        gl.use_program(Some(&self.line));
        let (ls, lc) = draw_layer(gl, &self.locs, &self.levels[lvl], vis_ref);
        if self.mat_lines.n > 0 {
            draw_layer(gl, &self.locs, &self.mat_lines, None);
        }
        let (ds, dc) = if self.dashed.n > 0 { draw_layer(gl, &self.locs, &self.dashed, vis_ref) } else { (0, 0) };
        self.last = (ls + bs + ds, lc + bc + dc);
        // Plasma-Anfahrten, Laser-Haltestege über den Linien
        if self.leads.n > 0 {
            draw_layer(gl, &self.locs, &self.leads, vis_ref);
        }
        if self.tabs_over.n > 0 {
            draw_layer(gl, &self.locs, &self.tabs_over, vis_ref);
        }
        // Plasma: Ankörn-Kreuz, Einstich (Scheibe mit weißem Rand), Richtungspfeil – in Bildschirm-Pixeln
        let (mut cross_b, mut rings) = (Batch::default(), Batch::default());
        let mut tris: Vec<(Rgba, Vec<f32>)> = vec![];
        let white = [255u8, 255, 255, 255];
        let kf = k as f32;
        let disc = |x: f32, y: f32, r: f32| -> Vec<f32> {
            let n = 24;
            (0..n)
                .flat_map(|i| {
                    let (a0, a1) = (i as f32 / n as f32 * std::f32::consts::TAU, (i + 1) as f32 / n as f32 * std::f32::consts::TAU);
                    [x, -y, x + r * a0.cos(), -(y + r * a0.sin()), x + r * a1.cos(), -(y + r * a1.sin())]
                })
                .collect()
        };
        for (i, id) in self.order.iter().enumerate() {
            if !whole && !vis.get(i).copied().unwrap_or(false) {
                continue;
            }
            let Some(l) = self.geos.get(id).and_then(|g| g.leads.as_ref()) else { continue };
            let scr = |p: [f64; 2]| (sx(p[0]) as f32, sy(p[1]) as f32);
            if let Some(sp) = l.spot {
                let (x, y) = scr(sp);
                cross_b.line([x - 6.0 * kf, -y, x + 6.0 * kf, -y], 1.5, l.col);
                cross_b.line([x, -(y - 6.0 * kf), x, -(y + 6.0 * kf)], 1.5, l.col);
                tris.push((white, disc(x, y, 2.0 * kf)));
            }
            for p in &l.pierces {
                let (x, y) = scr(*p);
                tris.push((l.col, disc(x, y, 3.2 * kf)));
                let n = 24;
                let r = 3.2 * kf;
                for j in 0..n {
                    let (a0, a1) = (j as f32 / n as f32 * std::f32::consts::TAU, (j + 1) as f32 / n as f32 * std::f32::consts::TAU);
                    rings.line([x + r * a0.cos(), -(y + r * a0.sin()), x + r * a1.cos(), -(y + r * a1.sin())], 1.5, white);
                }
            }
            for (a, b) in &l.arrows {
                let ((ax, ay), (bx, by)) = (scr(*a), scr(*b));
                let d = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
                if d > 12.0 * kf {
                    let (ux, uy) = ((bx - ax) / d, (by - ay) / d);
                    let along = (22.0 * kf).min(d * 0.5);
                    let (tx, ty) = (ax + ux * along, ay + uy * along);
                    let p = [(tx + ux * 5.0 * kf, ty + uy * 5.0 * kf), (tx - ux * 3.0 * kf - uy * 4.0 * kf, ty - uy * 3.0 * kf + ux * 4.0 * kf), (tx - ux * 3.0 * kf + uy * 4.0 * kf, ty - uy * 3.0 * kf - ux * 4.0 * kf)];
                    tris.push((l.col, p.iter().flat_map(|q| [q.0, -q.1]).collect()));
                }
            }
        }
        if cross_b.len() > 0 || !tris.is_empty() {
            let screen = |u: &[WebGlUniformLocation]| {
                gl.uniform1f(Some(&u[1]), 1.0);
                gl.uniform2f(Some(&u[2]), 0.0, 0.0);
                gl.uniform1f(Some(&u[3]), 0.0);
            };
            screen(&self.u_line);
            if cross_b.len() > 0 {
                upload(gl, &mut self.grid, &cross_b, GL::STREAM_DRAW);
                draw_layer(gl, &self.locs, &self.grid, None);
            }
            gl.use_program(Some(&self.fill));
            screen(&self.u_fill);
            gl.bind_vertex_array(Some(&self.mark_vao));
            gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.mark_buf));
            for (c, v) in &tris {
                let (r, g, b, a) = f(*c);
                gl.uniform4f(Some(&self.u_fill[4]), r, g, b, a);
                // SAFETY: wie upload – buffer_data kopiert sofort
                unsafe { gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &js_sys::Float32Array::view(v), GL::STREAM_DRAW) };
                gl.draw_arrays(GL::TRIANGLES, 0, (v.len() / 2) as i32);
            }
            gl.bind_vertex_array(None);
            gl.use_program(Some(&self.line));
            if rings.len() > 0 {
                upload(gl, &mut self.grid, &rings, GL::STREAM_DRAW);
                draw_layer(gl, &self.locs, &self.grid, None);
            }
        }

        // Werkzeug-Marken T1, T2 … (über den Formen, unter dem Fadenkreuz – wie im Fenster)
        self.draw_badges(&fr);
        // Namen über den Betten
        if !bare {
            self.draw_bed_labels(&fr);
        }
        gl.use_program(Some(&self.line));

        // Maschinen-Fadenkreuz (Bildschirm-Pixel): Kreis 6 px, Kreuz 12 px, rot
        if let Some((cx, cy)) = self.cross.filter(|c| c.0.is_finite() && c.1.is_finite()) {
            let (mx, my) = (sx(cx * MM_TO_PIXEL) as f32, sy(cy * MM_TO_PIXEL) as f32);
            let (r, l) = (6.0 * k as f32, 12.0 * k as f32);
            let mut cb = Batch::default();
            // Bildschirm-Lage: Maßstab 1, keine Verschiebung, y umgedreht (der Shader rechnet bedh − y)
            let n = 32;
            for i in 0..n {
                let (a0, a1) = (i as f32 / n as f32 * std::f32::consts::TAU, (i + 1) as f32 / n as f32 * std::f32::consts::TAU);
                cb.line([mx + r * a0.cos(), -(my + r * a0.sin()), mx + r * a1.cos(), -(my + r * a1.sin())], 1.5, red_cross());
            }
            cb.line([mx - l, -my, mx + l, -my], 1.5, red_cross());
            cb.line([mx, -(my - l), mx, -(my + l)], 1.5, red_cross());
            gl.uniform1f(Some(&self.u_line[1]), 1.0);
            gl.uniform2f(Some(&self.u_line[2]), 0.0, 0.0);
            gl.uniform1f(Some(&self.u_line[3]), 0.0);
            upload(gl, &mut self.grid, &cb, GL::STREAM_DRAW);
            draw_layer(gl, &self.locs, &self.grid, None);
        }
        if finish {
            gl.finish();
        }
    }
}
