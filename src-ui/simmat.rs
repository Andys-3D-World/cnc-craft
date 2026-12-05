//! MATERIAL, WERKZEUG UND MASCHINE DER SIMULATION, gezeichnet von Rust (Schalter „Rust“; wie sim/simCarveGl.ts).
//! Das Höhenraster liegt als Textur auf der Grafikkarte (nur der geänderte Ausschnitt wird nachgeladen); jede Zelle holt
//! ihre Höhe selbst aus der Textur. Dazu Seitenwände, Fräser bzw. Laserkopf/Brenner mit Strahl und die Maschine
//! drumherum. Die Nummernliste der Oberfläche (carveChunks.ts) und die Netze (machineMesh.ts, toolMesh) kommen fertig
//! aus dem Fenster; Rust rechnet je Bild Kamera, Drehachse und Werkzeug-Lage und zeichnet. Nur Anzeige.

use super::*;
use serde::Deserialize;
use std::f64::consts::PI;
use web_sys::WebGlFramebuffer;

const STOCK_VS: &str = r#"#version 300 es
precision highp float; precision highp sampler2D;
uniform sampler2D u_h;
uniform ivec2 u_n;          // Zellen
uniform vec3 u_grid;        // x0, y0, Zellgröße
uniform float u_T;          // Dicke
uniform int u_side;         // 0 = Oberfläche, 1..4 = Wand unten/oben/links/rechts (Drehachse: 3/4 = Enden)
uniform int u_kind;         // 0 = Höhe (Fräse), 1 = Dosis (Laser/Plasma, Oberfläche bleibt bei 0)
uniform vec2 u_cyl;         // Radius (0 = flach), 1 = Achse entlang Y
uniform float u_spin;       // Drehachse: so weit ist das Teil gedreht (rad)
uniform int u_body;         // 1 = rund/Kegel, 2 = eckig
uniform vec4 u_rev;         // r0, r1, Länge, Radius für den Winkel
uniform vec4 u_face[12];    // Anfang, Ende, Abstand zur Achse, Winkel (rad)
uniform int u_nf; uniform float u_per; uniform sampler2D u_off; uniform int u_edge;

uniform vec2 u_size; uniform vec2 u_origin; uniform vec3 u_center; uniform vec4 u_rot; uniform float u_scale; uniform float u_dscale;
vec4 project(vec3 p) {
  vec3 d = p - u_center;
  float x = d.x * u_rot.x - d.y * u_rot.y;
  float yv = d.x * u_rot.y + d.y * u_rot.x;
  float y = yv * u_rot.z + d.z * u_rot.w;
  float depth = d.z * u_rot.z - yv * u_rot.w;
  vec2 s = vec2(u_origin.x + x * u_scale, u_origin.y - y * u_scale);
  return vec4(s.x / u_size.x * 2.0 - 1.0, 1.0 - s.y / u_size.y * 2.0, -depth * u_dscale, 1.0);
}
const vec3 LIGHT = normalize(vec3(-0.45, -0.6, 0.75));

out vec3 v_n; out float v_z; out float v_d; out vec2 v_xy; out float v_side; out vec3 v_p; out float v_e; out vec3 v_w;
float V(int i, int j) {
  if (u_cyl.x > 0.0) j = (j % u_n.y + u_n.y) % u_n.y;
  return texelFetch(u_h, ivec2(clamp(i, 0, u_n.x - 1), clamp(j, 0, u_n.y - 1)), 0).r;
}
float H(int i, int j) { return u_kind == 0 ? max(V(i, j), -u_T) : 0.0; }
// Zelle (i, j) mit Höhe z -> Welt (Drehachse: um den Zylinder, Achse bei y = 0, z = -R)
vec3 P(float fi, float fj, float z) {
  float u = u_grid.x + (fi + 0.5) * u_grid.z, v = u_grid.y + (fj + 0.5) * u_grid.z;
  if (u_cyl.x <= 0.0) return vec3(u, v, z);
  vec2 q = vec2(0.0);       // quer, Höhe über der Achse (am Teil, ungedreht)
  if (z > -1e5) {
    if (u_body == 2) {
      float w = mod(v, u_per);
      vec4 f = u_face[0];
      for (int k = 0; k < u_nf; k++) { f = u_face[k]; if (w < f.y) break; }
      float t = w - (f.x + f.y) * 0.5, rr = max(0.0, f.z + z), c = cos(f.w), s = sin(f.w);
      q = vec2((t * c + rr * s) * (u_cyl.y > 0.5 ? -1.0 : 1.0), -t * s + rr * c);
    } else {
      float r = mix(u_rev.x, u_rev.y, clamp(u / u_rev.z, 0.0, 1.0)), a = v / u_rev.w, rr = max(0.0, r + z);
      q = rr * vec2(sin(a), cos(a));
    }
  }
  float cs = cos(u_spin), sn = sin(u_spin);
  float py = q.x * cs - q.y * sn, pz = q.x * sn + q.y * cs - u_cyl.x;
  return u_cyl.y > 0.5 ? vec3(-py, u, pz) : vec3(u, py, pz);
}
// geglättete Höhe (3 × 3, nur fürs Licht): an den Stufen des Rasters keine hellen/dunklen Streifen an den Wänden
// Neben einem geglätteten Rand (u_off.b) zählen dessen Punkte auf der anderen Höhe wie die eigene: sonst bekommt das
// Licht dort wieder die Treppe des Rasters
// (Ein geglätteter Punkt selbst, fe = 1: alle anderen Höhen zählen wie die eigene – seine Wand bekommt ihr Licht im Fragment)
float HN(int i, int j, float z0, float fe) {
  float v = H(i, j);
  if (u_edge == 1 && abs(v - z0) > 3.0 * u_grid.z) {
    if (fe > 0.5) return z0;
    if (u_cyl.x > 0.0) j = (j % u_n.y + u_n.y) % u_n.y;
    if (texelFetch(u_off, ivec2(clamp(i, 0, u_n.x - 1), clamp(j, 0, u_n.y - 1)), 0).b > 0.5) return z0;
  }
  return v;
}
float HS(int i, int j, float z0, float fe) {
  return (4.0 * HN(i, j, z0, fe) + 2.0 * (HN(i + 1, j, z0, fe) + HN(i - 1, j, z0, fe) + HN(i, j + 1, z0, fe) + HN(i, j - 1, z0, fe))
    + HN(i + 1, j + 1, z0, fe) + HN(i - 1, j + 1, z0, fe) + HN(i + 1, j - 1, z0, fe) + HN(i - 1, j - 1, z0, fe)) / 16.0;
}
vec3 PS(int i, int j, float z0, float fe) { return P(float(i), float(j), HS(i, j, z0, fe)); }
void main() {
  int k = gl_VertexID;
  int a = (k == 1 || k == 2 || k == 4) ? 1 : 0;       // Ecke entlang
  int b = (k == 2 || k == 4 || k == 5) ? 1 : 0;       // Ecke quer / oben
  int q = gl_InstanceID;
  bool cyl = u_cyl.x > 0.0;
  int i, j; float z; vec3 n; vec3 p; float d = 0.0, e = 0.0; vec3 w = vec3(0.0);
  if (u_side == 0) {
    // Eckpunkt = Rasterpunkt (Nummernliste aus carveChunks.ts, jeder Punkt wird nur einmal gerechnet)
    i = k % u_n.x; j = k / u_n.x;
    z = H(i, j); d = V(i, j);
    // Rand glätten: Verschiebung aus dem Kanten-Bild (EDGE_FS, nur an steilen Stufen gesetzt)
    vec4 eo = u_edge == 1 ? texelFetch(u_off, ivec2(i, j), 0) : vec4(0.0);
    vec2 sh = eo.b > 0.5 ? (eo.rg - 0.5) * 4.0 : vec2(0.0);
    e = eo.b > 0.5 ? 1.0 : 0.0;
    // Licht an der Wand: waagrecht, weg vom Material (flach; auf der Drehachse gilt die Fläche selbst)
    float wa = (eo.a - 0.5) * 6.2831853;
    if (e > 0.5 && !cyl) w = vec3(-cos(wa), -sin(wa), 0.0);
    p = P(float(i) + sh.x, float(j) + sh.y, z);
    n = normalize(cross(PS(i + 1, j, z, e) - PS(i - 1, j, z, e), PS(i, j + 1, z, e) - PS(i, j - 1, z, e)));
    // eckig, Achse entlang Y: das Band läuft andersherum – sonst zeigte die Normale nach innen
    if (u_body == 2 && u_cyl.y > 0.5) n = -n;
  } else if (cyl) {
    // Enden: Fächer von der Achse zum Rand
    i = u_side == 3 ? 0 : u_n.x - 1; j = q + a;
    z = b == 1 ? H(i, j) : -1e6;
    p = P(float(i), float(j), z);
    vec3 ax = u_cyl.y > 0.5 ? vec3(0, 1, 0) : vec3(1, 0, 0);
    n = u_side == 3 ? -ax : ax;
  } else {
    bool alongX = u_side <= 2;
    int e = q + a;
    i = alongX ? e : (u_side == 3 ? 0 : u_n.x - 1);
    j = alongX ? (u_side == 1 ? 0 : u_n.y - 1) : e;
    z = b == 1 ? H(i, j) : -u_T;
    p = P(float(i), float(j), z);
    n = u_side == 1 ? vec3(0, -1, 0) : u_side == 2 ? vec3(0, 1, 0) : u_side == 3 ? vec3(-1, 0, 0) : vec3(1, 0, 0);
  }
  gl_Position = project(p);
  v_n = n; v_z = z; v_d = d; v_xy = vec2(u_grid.x + float(i) * u_grid.z, u_grid.y + float(j) * u_grid.z); v_side = float(u_side);
  v_p = p; v_e = e; v_w = w;
}"#;

/// Rand glätten, Schritt 1: je Rasterpunkt an einer Stufe (Loch-, Taschen-, Konturrand) der Punkt auf der Kante in der
/// Nähe. Kante = Rand der eigenen Höhe, weichgezeichnet über 9 × 9 Zellen (Binomial). r, g = Kantenpunkt − Punkt
/// (Zellen, ±1), b = Richtung bergauf (0..1 = eine Umdrehung), a = 0: keine Stufe, 0,25: Stufe an einem Hang (bleibt),
/// 0,5: Stufe ohne sicheren Kantenpunkt, 1: mit
const EDGE_VS: &str = r#"#version 300 es
void main() {
  vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  gl_Position = vec4(p, 0.0, 1.0);
}"#;
const EDGE_FS: &str = r#"#version 300 es
precision highp float; precision highp int; precision highp sampler2D;
uniform sampler2D u_h; uniform ivec2 u_n; uniform float u_T; uniform int u_wrap; uniform float u_cell;
out vec4 o;
float H(int i, int j) {
  if (u_wrap == 1) j = (j % u_n.y + u_n.y) % u_n.y;
  return max(texelFetch(u_h, ivec2(clamp(i, 0, u_n.x - 1), clamp(j, 0, u_n.y - 1)), 0).r, -u_T);
}
void main() {
  int i = int(gl_FragCoord.x), j = int(gl_FragCoord.y);
  o = vec4(0.5, 0.5, 0.0, 0.0);
  // Stufe = ein Nachbar mehr als 3 Zellen höher oder tiefer; ein Nachbar knapp daneben heißt Hang (V-Fräser, Kuppel): bleibt
  float z0 = H(i, j), tolS = 0.35 * u_cell, nd = 0.0;
  bool step = false, slope = false;
  for (int b = -1; b <= 1; b++) for (int a = -1; a <= 1; a++) {
    float dd = H(i + a, j + b) - z0, d = abs(dd);
    if (d > 3.0 * u_cell) { step = true; if (d > abs(nd)) nd = dd; }
    else if (d > tolS) slope = true;
  }
  if (!step) return;
  if (slope) { o.a = 0.25; return; }            // Stufe an einem Hang (Wendel-Einfahrt, Rampe): bleibt, Nachbarn laufen aus
  // Kante = Rand der eigenen Höhe (1 = gleiche Höhe, 0 = alles andere): so passt es auch, wo drei Höhen zusammenkommen
  // (Haltesteg-Ende) – beide Seiten einer Wand finden dieselbe Linie
  float W[9] = float[9](1.0, 8.0, 28.0, 56.0, 70.0, 56.0, 28.0, 8.0, 1.0);
  float D[9] = float[9](-1.0, -6.0, -14.0, -14.0, 0.0, 14.0, 14.0, 6.0, 1.0);
  float S = 0.0; vec2 g = vec2(0.0);
  for (int b = 0; b < 9; b++) for (int a = 0; a < 9; a++) {
    float x = abs(H(i + a - 4, j + b - 4) - z0) <= tolS ? 1.0 : 0.0;
    S += W[a] * W[b] * x;
    g += vec2(D[a] * W[b], W[a] * D[b]) * x;
  }
  S /= 65536.0; g /= 32768.0;
  float g2 = dot(g, g);
  if (g2 < 1e-12) return;
  vec2 sh = -(S - 0.5) / g2 * g;
  // Richtung bergauf (für beide Seiten einer Wand gleich). Nicht atan(-g): bei g.x = 0 wird daraus −0, und manche Grafikkarten
  // drehen den Winkel dann um 180° (gesehen an einer waagrechten Lochkante – die Wand war dort dunkel)
  float l = length(sh), ang = atan(g.y, g.x + 1e-12) / 6.2831853 + (nd > 0.0 ? 1.0 : 0.5);
  o = vec4(clamp(sh * 0.5 + 0.5, 0.0, 1.0), fract(ang), l < 0.95 ? 1.0 : 0.5);
}"#;
/// Rand glätten, Schritt 2: durch die Kantenpunkte der Nachbarn (gleiche Richtung, ±8 Zellen) eine Parabel legen und den
/// Punkt quer zur Kante darauf setzen. Schritt 1 allein folgt noch den Treppenstufen des Rasters (bis 8 Zellen lang).
/// r, g = Verschiebung (Zellen, ±2), b = 1: gesetzt, a = Richtung bergauf wie in Schritt 1
const EDGE2_FS: &str = r#"#version 300 es
precision highp float; precision highp int; precision highp sampler2D;
uniform sampler2D u_e; uniform ivec2 u_n; uniform int u_wrap;
out vec4 o;
vec4 E(int i, int j) {
  if (u_wrap == 1) j = (j % u_n.y + u_n.y) % u_n.y;
  if (i < 0 || j < 0 || i >= u_n.x || j >= u_n.y) return vec4(0.0);
  return texelFetch(u_e, ivec2(i, j), 0);
}
void main() {
  int i = int(gl_FragCoord.x), j = int(gl_FragCoord.y);
  o = vec4(0.5, 0.5, 0.0, 1.0);
  vec4 e = E(i, j);
  if (e.a < 0.375) return;
  float a0 = (e.b - 0.5) * 6.2831853;
  vec2 nn = vec2(cos(a0), sin(a0)), tt = vec2(-nn.y, nn.x);
  float s0 = 0.0, s1 = 0.0, s2 = 0.0, s3 = 0.0, s4 = 0.0, u0 = 0.0, u1 = 0.0, u2 = 0.0, dj = 99.0;
  for (int b = -8; b <= 8; b++) for (int a = -8; a <= 8; a++) {
    vec4 q = E(i + a, j + b);
    if (q.a > 0.1 && q.a < 0.375) dj = min(dj, length(vec2(float(a), float(b))));
    if (q.a < 0.75 || cos((q.b - 0.5) * 6.2831853 - a0) < 0.8) continue;
    vec2 c = vec2(float(a), float(b)) + (q.rg - 0.5) * 2.0;
    float s = dot(c, tt), u = dot(c, nn);
    if (abs(u) > 2.5) continue;
    float w = exp(-s * s / 40.0), ws = w * s, ws2 = ws * s;
    s0 += w; s1 += ws; s2 += ws2; s3 += ws2 * s; s4 += ws2 * s * s;
    u0 += w * u; u1 += ws * u; u2 += ws2 * u;
  }
  float own = dot((e.rg - 0.5) * 2.0, nn), A;
  if (s0 < 1.5) {
    if (e.a < 0.75) return;
    A = own;
  } else {
    // Parabel nur mit Punkten auf beiden Seiten; am Ende einer Kante (nur eine Seite) gerade oder Mittel – sonst schießt sie hinaus
    float m = abs(s1 / s0);
    float det = s0 * (s2 * s4 - s3 * s3) - s1 * (s1 * s4 - s3 * s2) + s2 * (s1 * s3 - s2 * s2);
    float d2 = s0 * s2 - s1 * s1;
    if (m < 1.5 && det > 1e-3 * s0 * s2 * s4) A = (u0 * (s2 * s4 - s3 * s3) - s1 * (u1 * s4 - s3 * u2) + s2 * (u1 * s3 - s2 * u2)) / det;
    else if (m < 3.0 && d2 > 1e-3 * s0 * s2) A = (u0 * s2 - s1 * u1) / d2;
    else A = u0 / s0;
    // nicht weit weg vom eigenen Kantenpunkt: sonst klappen Dreiecke über ihre Nachbarn
    if (e.a > 0.75) A = clamp(A, own - 0.5, own + 0.5);
  }
  // zu einer Stufe am Hang hin (bleibt stehen) sanft auslaufen: sonst klappen dort Dreiecke um
  A *= smoothstep(2.0, 7.0, dj);
  vec2 sh = A * nn;
  float l = length(sh);
  if (l > 1.0) sh /= l;
  o = vec4(sh * 0.25 + 0.5, 1.0, e.b);
}"#;
/// so weit reichen die beiden Schritte um einen Punkt (Zellen)
const EDGE_R: i32 = 5;
const EDGE2_R: i32 = 9;

const STOCK_FS: &str = r#"#version 300 es
precision highp float; precision highp int;
uniform sampler2D u_tex;    // Oberfläche des Materials (materialView.ts)
uniform vec3 u_base; uniform vec3 u_core; uniform vec3 u_burn; uniform vec3 u_layers;
uniform float u_ply;        // Sperrholz: Lagendicke (mm), 0 = keins
uniform float u_darken;     // gefräste Stellen nach Tiefe dunkler (Holz 1, Metall wenig)
uniform float u_gloss; uniform vec3 u_view;
uniform float u_T;
uniform int u_kind; uniform float u_cut; uniform float u_plasma; uniform float u_cylR;
in vec3 v_n; in float v_z; in float v_d; in vec2 v_xy; in float v_side; in vec3 v_p; in float v_e; in vec3 v_w;
out vec4 o;
const vec3 LIGHT = normalize(vec3(-0.45, -0.6, 0.75));
void main() {
  bool top = v_side < 0.5;
  // Kachel = 200 mm; in 3D feiner (80 mm) und ruhiger, sonst wirken die Jahresringe wie Wellen
  vec3 t = mix(u_base, texture(u_tex, v_xy / 80.0).rgb, 0.65);
  vec3 grain = (t + 0.03) / (u_base + 0.03);                         // Muster der Oberfläche (um 1)
  bool cut = !top || (u_kind == 0 && v_z < -0.004);
  vec3 c = cut ? u_core * grain : t;
  // Sperrholz: Lagen mit Leimfuge, jede zweite Lage quer (etwas dunkler)
  if (u_ply > 0.0 && cut) {
    float f = -v_z / u_ply;
    c *= mod(floor(f), 2.0) < 0.5 ? 1.0 : 0.9;
    if (fract(f) < 0.07 && -v_z > 0.05) c = u_layers;
  }
  if (u_kind == 0) {
    if (top && u_cylR <= 0.0 && v_z < -u_T + 0.01) discard;          // durchgefräst
    float depth = clamp(-v_z / u_T, 0.0, 1.0);
    if (top && cut) c *= 1.0 - u_darken * (0.1 + 0.2 * depth);       // gefräste Flächen etwas dunkler, tiefer dunkler
  } else if (top) {
    // durchgeschnitten (Schwelle halbiert: dünne Schnitte sind sonst zwischen den Zellen-Ecken gestrichelt)
    if (v_d >= u_cut * 0.5) discard;
    if (u_plasma > 0.5) c = mix(c, vec3(0.36, 0.27, 0.42), clamp(v_d / 0.6, 0.0, 1.0) * 0.75);   // Anlauffarbe
    else c = mix(c, u_burn, 1.0 - exp(-6.0 * v_d));                  // Brandspur
  }
  if (!top) c *= 0.92;
  vec3 n = normalize(v_n);
  // geglätteter Rand (EDGE2_FS): Licht je Dreieck – die Wand steht senkrecht auf der glatten Kante, oben und unten bleibt flach
  // Wand mit nur einem Teil der Ecken geglättet (Haltesteg-Ende): ebenso je Dreieck – mit den Ecken-Normalen (die oben
  // flach gerechnet sind) war dort ein heller senkrechter Streifen
  if (top && v_e > 0.001) {
    vec3 fn = cross(dFdx(v_p), dFdy(v_p));
    if (dot(fn, fn) > 1e-20) {
      fn = normalize(fn);
      if (dot(fn, u_view) < 0.0) fn = -fn;
      if (v_e > 0.999 || abs(fn.z) < 0.7) n = fn;   // alle drei Ecken geglättet, oder steile Wand; sonst (Übergang) weich
    }
    if (abs(n.z) < 0.7 && dot(v_w, v_w) > 0.04) n = normalize(v_w);  // Wand: weich entlang der Kante
  }
  // ganz flaches Dreieck (alle Ecken gleich hoch): Licht von oben. Neben einem Rand-Punkt, der nicht geglättet wurde
  // (Haltesteg-Ende, wo drei Höhen zusammenkommen), zogen die schrägen Ecken-Normalen sonst dunkle Flecken auf die Fläche
  if (top && u_cylR <= 0.0) {
    float dz = abs(dFdx(v_p.z)) + abs(dFdy(v_p.z)), dxy = length(dFdx(v_p.xy)) + length(dFdy(v_p.xy));
    if (dz < 1e-4 * dxy) n = vec3(0.0, 0.0, 1.0);
  }
  float l = 0.4 + 0.62 * max(dot(n, LIGHT), 0.0);
  // Glanz: Glanzlicht + angedeuteter heller Himmel in der Spiegelung (Metall, Acryl)
  vec3 h = normalize(LIGHT + u_view);
  float spec = u_gloss * pow(max(dot(n, h), 0.0), 8.0 + 70.0 * u_gloss) * 0.9;
  float sky = clamp(reflect(-u_view, n).z * 0.5 + 0.5, 0.0, 1.0);
  c *= mix(1.0, 0.75 + 0.45 * sky, u_gloss * 0.6);
  o = vec4(c * l + spec * mix(vec3(1.0), c, 0.3), 1.0);
}"#;

const MESH_VS: &str = r#"#version 300 es
precision highp float;
in vec3 a_p; in vec3 a_n; in vec4 a_c;
uniform vec3 u_at;
uniform vec2 u_zmap;        // z = x + z · y (Strahl/Lichtbogen auf Länge ziehen; sonst 0, 1)
uniform vec3 u_turn;        // Drehachse: cos, sin des Winkels, 1 = Achse entlang Y
uniform float u_spinA;      // Fräser dreht sich um seine Achse (rad), sonst 0

uniform vec2 u_size; uniform vec2 u_origin; uniform vec3 u_center; uniform vec4 u_rot; uniform float u_scale; uniform float u_dscale;
vec4 project(vec3 p) {
  vec3 d = p - u_center;
  float x = d.x * u_rot.x - d.y * u_rot.y;
  float yv = d.x * u_rot.y + d.y * u_rot.x;
  float y = yv * u_rot.z + d.z * u_rot.w;
  float depth = d.z * u_rot.z - yv * u_rot.w;
  vec2 s = vec2(u_origin.x + x * u_scale, u_origin.y - y * u_scale);
  return vec4(s.x / u_size.x * 2.0 - 1.0, 1.0 - s.y / u_size.y * 2.0, -depth * u_dscale, 1.0);
}
const vec3 LIGHT = normalize(vec3(-0.45, -0.6, 0.75));

out vec3 v_n; out vec4 v_c; out vec3 v_v;
vec3 turn(vec3 p) {
  // um die Achse (intern entlang X) drehen, dann wie gezeigt legen
  vec3 q = vec3(p.x, p.y * u_turn.x + p.z * u_turn.y, -p.y * u_turn.y + p.z * u_turn.x);
  return u_turn.z > 0.5 ? vec3(-q.y, q.x, q.z) : q;
}
void main() {
  float cs = cos(u_spinA), sn = sin(u_spinA);
  mat2 R = mat2(cs, sn, -sn, cs);
  vec3 p = vec3(R * a_p.xy, u_zmap.x + a_p.z * u_zmap.y);
  gl_Position = project(turn(p) + u_at); v_n = turn(vec3(R * a_n.xy, a_n.z)); v_c = a_c;
  // Richtung zum Betrachter (die Kamera schaut überall gleich: keine Perspektive)
  v_v = vec3(-u_rot.y * u_rot.w, -u_rot.x * u_rot.w, u_rot.z);
}"#;

const MESH_FS: &str = r#"#version 300 es
precision highp float;
in vec3 v_n; in vec4 v_c; in vec3 v_v;
out vec4 o;
const vec3 LIGHT = normalize(vec3(-0.45, -0.6, 0.75));
const vec3 KEY = normalize(vec3(-0.55, -0.75, 0.2));
const vec3 RIM = normalize(vec3(0.85, 0.35, 0.1));
void main() {
  vec3 n = normalize(v_n);
  // Farbe über 1 = leuchtet (Strahl, Lichtbogen): ohne Licht
  if (v_c.r > 1.0) { o = vec4((v_c.rgb - 1.0) * v_c.a, v_c.a); return; }
  if (v_c.a > 1.0) {
    // Deckkraft über 1 = blankes Metall (Fräser, Schaft, Spannmutter): spiegelt zwei helle Flächen und den Himmel
    float a = v_c.a - 1.0;
    vec3 V = normalize(v_v);
    if (dot(n, V) < 0.0) n = -n;
    vec3 r = reflect(-V, n);
    vec3 rh = normalize(vec3(r.xy, r.z * 0.4));
    float key = pow(max(dot(rh, KEY), 0.0), 3.0);
    float rim = pow(max(dot(rh, RIM), 0.0), 14.0);
    float sky = smoothstep(-0.95, 0.7, r.z);
    float diff = 0.5 + 0.5 * max(dot(n, LIGHT), 0.0);
    float fres = pow(1.0 - max(dot(n, V), 0.0), 3.0);
    vec3 c = v_c.rgb * (0.22 + 0.34 * diff + 0.4 * sky + 0.75 * key) + vec3(pow(key, 3.0) * 0.5 + rim * 0.45 + fres * 0.15);
    o = vec4(c * a, a);
    return;
  }
  float l = 0.45 + 0.55 * abs(dot(n, LIGHT));
  float spec = pow(max(dot(reflect(-LIGHT, n), vec3(0.0, 0.0, 1.0)), 0.0), 18.0) * 0.35;
  o = vec4((v_c.rgb * l + spec) * v_c.a, v_c.a);
}"#;

/// Bild-Angaben, die sich je Bild ändern (simCarveGlRust.ts baut sie)
#[derive(Deserialize)]
struct Frame {
    w: f64,
    h: f64,
    dpr: f64,
    ox: f64,
    oy: f64,
    center: [f64; 3],
    yaw: f64,
    pitch: f64,
    scale: f64,
    nx: i32,
    ny: i32,
    x0: f64,
    y0: f64,
    cell: f64,
    t: f64,
    /// 0 Fräse, 1 Laser, 2 Plasma
    kind: i32,
    cut: f64,
    cyl: Option<Cyl>,
    spin_now: Option<f64>,
    look: Look,
    tool: Option<Tool>,
    env: bool,
    now: f64,
}

#[derive(Deserialize)]
struct Cyl {
    r: f64,
    along_y: bool,
    /// 1 rund/Kegel, 2 eckig
    body: i32,
    per: f64,
    rev: [f64; 4],
    /// je Fläche: Anfang, Ende, Abstand zur Achse, Winkel (rad)
    faces: Vec<f32>,
}

#[derive(Deserialize)]
struct Look {
    base: [f64; 3],
    core: [f64; 3],
    burn: [f64; 3],
    layers: [f64; 3],
    ply: f64,
    darken: f64,
    gloss: f64,
}

#[derive(Deserialize)]
struct Tool {
    x: f64,
    y: f64,
    z: f64,
    /// 0 Fräse, 1 Laser, 2 Plasma
    kind: i32,
    on: bool,
    spin: bool,
}

const STOCK_U: [&str; 28] = [
    "u_size", "u_origin", "u_center", "u_rot", "u_scale", "u_dscale", "u_h", "u_n", "u_grid",
    "u_T", "u_side", "u_kind", "u_cyl", "u_body", "u_rev", "u_face", "u_nf", "u_per", "u_burn",
    "u_cut", "u_plasma", "u_cylR", "u_spin", "u_tex", "u_base", "u_core", "u_layers", "u_ply",
];
const STOCK_U2: [&str; 5] = ["u_darken", "u_gloss", "u_view", "u_off", "u_edge"];
const MESH_U: [&str; 10] = [
    "u_size", "u_origin", "u_center", "u_rot", "u_scale", "u_dscale", "u_at", "u_zmap", "u_turn",
    "u_spinA",
];
/// Abstand Düse – Werkstück beim Laser (mm), wie LASER_FOCUS in simCarveGl.ts
const LASER_FOCUS: f64 = 6.0;

type Loc = HashMap<&'static str, WebGlUniformLocation>;

#[wasm_bindgen]
pub struct SimMaterial {
    gl: GL,
    canvas: HtmlCanvasElement,
    stock: WebGlProgram,
    mesh: WebGlProgram,
    sloc: Loc,
    mloc: Loc,
    vao: WebGlVertexArrayObject,
    heights: Option<WebGlTexture>,
    look: Option<WebGlTexture>,
    index: Option<WebGlBuffer>,
    tool_vao: Option<(WebGlVertexArrayObject, WebGlBuffer)>,
    tool_n: [i32; 3],
    env_vao: Option<(WebGlVertexArrayObject, WebGlBuffer)>,
    env_parts: HashMap<String, (i32, i32)>,
    spin_a: f64,
    spin_at: f64,
    edge_prog: WebGlProgram,
    eloc: Loc,
    edge2_prog: WebGlProgram,
    eloc2: Loc,
    /// Kanten-Bilder (Schritt 1, Schritt 2) mit Zeichenflächen, Größe
    edge: Option<Edge>,
    /// noch neu zu rechnender Ausschnitt des Kanten-Bilds [i0, j0, i1, j1)
    edge_dirty: Option<[i32; 4]>,
    /// eigene Kopie des Höhenrasters (für die Kacheln der Oberfläche) mit Größe
    hcopy: Vec<f32>,
    hsize: (usize, usize),
    /// Kacheln der Oberfläche (chunks.rs) und Platz für eine Kachel
    chunks: Option<crate::chunks::ChunkGrid>,
    scratch: Vec<u32>,
}

struct Edge {
    tex: [WebGlTexture; 2],
    fb: [WebGlFramebuffer; 2],
    nx: i32,
    ny: i32,
}

fn locs(gl: &GL, p: &WebGlProgram, names: &[&'static str]) -> Loc {
    let mut m = HashMap::new();
    for n in names {
        if let Some(l) = gl.get_uniform_location(p, n) {
            m.insert(*n, l);
        }
    }
    m
}

#[wasm_bindgen]
impl SimMaterial {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement, antialias: bool) -> Result<SimMaterial, JsValue> {
        let opts = js_sys::Object::new();
        for (k, v) in [
            ("antialias", antialias),
            ("premultipliedAlpha", true),
            ("alpha", true),
            ("depth", true),
        ] {
            js_sys::Reflect::set(&opts, &k.into(), &v.into())?;
        }
        let gl: GL = canvas
            .get_context_with_context_options("webgl2", &opts)?
            .ok_or("no WebGL2")?
            .dyn_into()?;
        let stock = program(&gl, STOCK_VS, STOCK_FS)?;
        let mesh = program(&gl, MESH_VS, MESH_FS)?;
        let mut sloc = locs(&gl, &stock, &STOCK_U);
        sloc.extend(locs(&gl, &stock, &STOCK_U2));
        let mloc = locs(&gl, &mesh, &MESH_U);
        let vao = gl.create_vertex_array().ok_or("vao")?;
        let edge_prog = program(&gl, EDGE_VS, EDGE_FS)?;
        let eloc = locs(&gl, &edge_prog, &["u_h", "u_n", "u_T", "u_wrap", "u_cell"]);
        let edge2_prog = program(&gl, EDGE_VS, EDGE2_FS)?;
        let eloc2 = locs(&gl, &edge2_prog, &["u_e", "u_n", "u_wrap"]);
        Ok(SimMaterial {
            gl,
            canvas,
            stock,
            mesh,
            sloc,
            mloc,
            vao,
            heights: None,
            look: None,
            index: None,
            tool_vao: None,
            tool_n: [0; 3],
            env_vao: None,
            env_parts: HashMap::new(),
            spin_a: 0.0,
            spin_at: 0.0,
            edge_prog,
            eloc,
            edge2_prog,
            eloc2,
            edge: None,
            edge_dirty: None,
            hcopy: vec![],
            hsize: (0, 0),
            chunks: None,
            scratch: Vec::with_capacity(crate::chunks::CHUNK * crate::chunks::CHUNK * 6),
        })
    }

    /// Höhenraster: full = ganz neu (neue Textur), sonst nur den Ausschnitt [i0, i1) × [j0, j1)
    #[allow(clippy::too_many_arguments)]
    pub fn heights(
        &mut self,
        nx: i32,
        ny: i32,
        h: &js_sys::Float32Array,
        full: bool,
        i0: i32,
        j0: i32,
        i1: i32,
        j1: i32,
    ) -> Result<(), JsValue> {
        let gl = &self.gl;
        gl.active_texture(GL::TEXTURE0);
        if full || self.heights.is_none() {
            if let Some(t) = self.heights.take() {
                gl.delete_texture(Some(&t));
            }
            let t = gl.create_texture().ok_or("texture")?;
            gl.bind_texture(GL::TEXTURE_2D, Some(&t));
            for (k, v) in [
                (GL::TEXTURE_MIN_FILTER, GL::NEAREST),
                (GL::TEXTURE_MAG_FILTER, GL::NEAREST),
                (GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE),
                (GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameteri(GL::TEXTURE_2D, k, v as i32);
            }
            gl.pixel_storei(GL::UNPACK_ALIGNMENT, 4);
            gl.pixel_storei(GL::UNPACK_ROW_LENGTH, 0);
            gl.pixel_storei(GL::UNPACK_SKIP_PIXELS, 0);
            gl.pixel_storei(GL::UNPACK_SKIP_ROWS, 0);
            gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_array_buffer_view(
                GL::TEXTURE_2D,
                0,
                GL::R32F as i32,
                nx,
                ny,
                0,
                GL::RED,
                GL::FLOAT,
                Some(h),
            )?;
            self.heights = Some(t);
            self.edge_dirty = Some([0, 0, nx, ny]);
            // Kopie für die Kacheln; neues Raster = Kacheln neu
            self.hcopy = h.to_vec();
            self.hsize = (nx.max(0) as usize, ny.max(0) as usize);
            self.chunks = None;
            return Ok(());
        }
        gl.bind_texture(GL::TEXTURE_2D, self.heights.as_ref());
        if i1 <= i0 || j1 <= j0 {
            return Ok(());
        }
        // Kopie im Ausschnitt nachziehen (Zeile für Zeile)
        let (cx, cy) = self.hsize;
        if cx == nx as usize && cy == ny as usize && self.hcopy.len() == cx * cy {
            let (a, b) = (i0.max(0) as usize, (i1 as usize).min(cx));
            for j in j0.max(0) as usize..(j1 as usize).min(cy) {
                let o = j * cx;
                if b > a {
                    h.subarray((o + a) as u32, (o + b) as u32).copy_to(&mut self.hcopy[o + a..o + b]);
                }
            }
        }
        gl.pixel_storei(GL::UNPACK_ROW_LENGTH, nx);
        gl.pixel_storei(GL::UNPACK_SKIP_PIXELS, i0);
        gl.pixel_storei(GL::UNPACK_SKIP_ROWS, j0);
        let r = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_array_buffer_view(
            GL::TEXTURE_2D,
            0,
            i0,
            j0,
            i1 - i0,
            j1 - j0,
            GL::RED,
            GL::FLOAT,
            Some(h),
        );
        gl.pixel_storei(GL::UNPACK_ROW_LENGTH, 0);
        gl.pixel_storei(GL::UNPACK_SKIP_PIXELS, 0);
        gl.pixel_storei(GL::UNPACK_SKIP_ROWS, 0);
        self.edge_dirty = Some(match self.edge_dirty {
            Some(d) => [d[0].min(i0), d[1].min(j0), d[2].max(i1), d[3].max(j1)],
            None => [i0, j0, i1, j1],
        });
        r
    }

    /// eine Zeichenfläche mit Bild (RGBA8) für die Kanten-Schritte
    fn edge_target(gl: &GL, nx: i32, ny: i32) -> Option<(WebGlTexture, WebGlFramebuffer)> {
        let tx = gl.create_texture()?;
        let Some(fb) = gl.create_framebuffer() else {
            gl.delete_texture(Some(&tx));
            return None;
        };
        gl.active_texture(GL::TEXTURE2);
        gl.bind_texture(GL::TEXTURE_2D, Some(&tx));
        gl.tex_storage_2d(GL::TEXTURE_2D, 1, GL::RGBA8, nx, ny);
        for (k, v) in [
            (GL::TEXTURE_MIN_FILTER, GL::NEAREST),
            (GL::TEXTURE_MAG_FILTER, GL::NEAREST),
            (GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE),
            (GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameteri(GL::TEXTURE_2D, k, v as i32);
        }
        gl.bind_texture(GL::TEXTURE_2D, None);
        gl.active_texture(GL::TEXTURE0);
        gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&fb));
        gl.framebuffer_texture_2d(
            GL::FRAMEBUFFER,
            GL::COLOR_ATTACHMENT0,
            GL::TEXTURE_2D,
            Some(&tx),
            0,
        );
        let ok = gl.check_framebuffer_status(GL::FRAMEBUFFER) == GL::FRAMEBUFFER_COMPLETE;
        gl.bind_framebuffer(GL::FRAMEBUFFER, None);
        if !ok {
            gl.delete_texture(Some(&tx));
            gl.delete_framebuffer(Some(&fb));
            return None;
        }
        Some((tx, fb))
    }

    fn edge_drop(&mut self) {
        if let Some(e) = self.edge.take() {
            for k in 0..2 {
                self.gl.delete_texture(Some(&e.tex[k]));
                self.gl.delete_framebuffer(Some(&e.fb[k]));
            }
        }
    }

    /// Kanten-Bilder für den geänderten Ausschnitt neu rechnen (EDGE_FS, dann EDGE2_FS); false = geht nicht (ohne Glätten)
    fn edge_pass(&mut self, nx: i32, ny: i32, t: f64, cell: f64, wrap: bool) -> bool {
        let gl = self.gl.clone();
        if self.edge.as_ref().map(|e| (e.nx, e.ny)) != Some((nx, ny)) {
            self.edge_drop();
            let (Some(a), Some(b)) = (
                Self::edge_target(&gl, nx, ny),
                Self::edge_target(&gl, nx, ny),
            ) else {
                return false;
            };
            self.edge = Some(Edge {
                tex: [a.0, b.0],
                fb: [a.1, b.1],
                nx,
                ny,
            });
            self.edge_dirty = Some([0, 0, nx, ny]);
        }
        let Some(d) = self.edge_dirty.take() else {
            return true;
        };
        let Some(e) = &self.edge else {
            return false;
        };
        // Ausschnitt: was sich geändert hat, wirkt so weit wie der Schritt reicht
        let rect = |m: i32| -> Option<[i32; 4]> {
            let (mut j0, mut j1) = (d[1] - m, d[3] + m);
            if wrap && (j0 < 0 || j1 > ny) {
                j0 = 0;
                j1 = ny;
            }
            let r = [(d[0] - m).max(0), j0.max(0), (d[2] + m).min(nx), j1.min(ny)];
            (r[2] > r[0] && r[3] > r[1]).then_some(r)
        };
        let m1 = EDGE_R + 1;
        let (Some(r1), Some(r2)) = (rect(m1), rect(m1 + EDGE2_R)) else {
            return true;
        };
        // die Bilder hängen sonst noch an Einheit 2 und wären gleichzeitig Ziel
        gl.active_texture(GL::TEXTURE2);
        gl.bind_texture(GL::TEXTURE_2D, None);
        gl.viewport(0, 0, nx, ny);
        gl.enable(GL::SCISSOR_TEST);
        gl.disable(GL::DEPTH_TEST);
        gl.disable(GL::BLEND);
        gl.bind_vertex_array(Some(&self.vao));
        gl.active_texture(GL::TEXTURE0);
        let wrap_i = if wrap { 1 } else { 0 };
        // Schritt 1: Kantenpunkte aus den Höhen
        gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&e.fb[0]));
        gl.scissor(r1[0], r1[1], r1[2] - r1[0], r1[3] - r1[1]);
        gl.use_program(Some(&self.edge_prog));
        gl.bind_texture(GL::TEXTURE_2D, self.heights.as_ref());
        let l = &self.eloc;
        gl.uniform1i(l.get("u_h"), 0);
        gl.uniform2i(l.get("u_n"), nx, ny);
        gl.uniform1f(l.get("u_T"), t as f32);
        gl.uniform1i(l.get("u_wrap"), wrap_i);
        gl.uniform1f(l.get("u_cell"), cell as f32);
        gl.draw_arrays(GL::TRIANGLES, 0, 3);
        // Schritt 2: glatte Kurve durch die Kantenpunkte
        gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&e.fb[1]));
        gl.scissor(r2[0], r2[1], r2[2] - r2[0], r2[3] - r2[1]);
        gl.use_program(Some(&self.edge2_prog));
        gl.bind_texture(GL::TEXTURE_2D, Some(&e.tex[0]));
        let l = &self.eloc2;
        gl.uniform1i(l.get("u_e"), 0);
        gl.uniform2i(l.get("u_n"), nx, ny);
        gl.uniform1i(l.get("u_wrap"), wrap_i);
        gl.draw_arrays(GL::TRIANGLES, 0, 3);
        gl.disable(GL::SCISSOR_TEST);
        gl.bind_framebuffer(GL::FRAMEBUFFER, None);
        gl.bind_texture(GL::TEXTURE_2D, None);
        true
    }

    /// Oberflächen-Bild des Materials (Kachel aus materialView.ts)
    pub fn look(&mut self, tile: &HtmlCanvasElement) -> Result<(), JsValue> {
        let gl = &self.gl;
        gl.active_texture(GL::TEXTURE1);
        if self.look.is_none() {
            self.look = gl.create_texture();
        }
        gl.bind_texture(GL::TEXTURE_2D, self.look.as_ref());
        gl.pixel_storei(GL::UNPACK_ROW_LENGTH, 0);
        gl.pixel_storei(GL::UNPACK_SKIP_PIXELS, 0);
        gl.pixel_storei(GL::UNPACK_SKIP_ROWS, 0);
        gl.tex_image_2d_with_u32_and_u32_and_html_canvas_element(
            GL::TEXTURE_2D,
            0,
            GL::RGBA as i32,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            tile,
        )?;
        gl.generate_mipmap(GL::TEXTURE_2D);
        for (k, v) in [
            (GL::TEXTURE_MIN_FILTER, GL::LINEAR_MIPMAP_LINEAR),
            (GL::TEXTURE_MAG_FILTER, GL::LINEAR),
            (GL::TEXTURE_WRAP_S, GL::REPEAT),
            (GL::TEXTURE_WRAP_T, GL::REPEAT),
        ] {
            gl.tex_parameteri(GL::TEXTURE_2D, k, v as i32);
        }
        gl.active_texture(GL::TEXTURE0);
        Ok(())
    }

    /// Platz für die Nummernliste der Oberfläche (Anzahl Nummern)
    pub fn index_alloc(&mut self, total: i32) {
        let gl = &self.gl;
        if self.index.is_none() {
            self.index = gl.create_buffer();
        }
        gl.bind_vertex_array(Some(&self.vao));
        gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, self.index.as_ref());
        gl.buffer_data_with_i32(GL::ELEMENT_ARRAY_BUFFER, total * 4, GL::DYNAMIC_DRAW);
    }

    /// Nummernliste der Oberfläche aus der eigenen Kopie der Höhen (chunks.rs, wie ChunkGrid in carveChunks.ts).
    /// all = alle Kacheln neu, sonst nur die berührten (Nummer ci | cj << 16) samt Nachbarn. Neues Raster oder andere
    /// Art: alles neu. Antwort: Zeichen-Abschnitte [Anfang, Anzahl, …] für render
    pub fn surface(&mut self, wrap: bool, simplify: bool, floor: f64, all: bool, touched: &[u32]) -> Vec<u32> {
        let (nx, ny) = self.hsize;
        if nx < 2 || ny < 2 || self.hcopy.len() < nx * ny {
            return vec![];
        }
        let same = self.chunks.as_ref().is_some_and(|g| {
            g.nx == nx && g.ny == ny && g.wrap == wrap && g.simplify == simplify && g.floor.to_bits() == floor.to_bits()
        });
        let mut all = all;
        if !same {
            let g = crate::chunks::ChunkGrid::new(nx, ny, wrap, simplify, floor);
            self.index_alloc(g.total as i32);
            self.chunks = Some(g);
            all = true;
        }
        let Some(mut g) = self.chunks.take() else { return vec![] };
        let list: Vec<usize> = if all { (0..g.count.len()).collect() } else { g.around(touched) };
        let mut out = std::mem::take(&mut self.scratch);
        let gl = self.gl.clone();
        gl.bind_vertex_array(Some(&self.vao));
        gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, self.index.as_ref());
        for k in list {
            let n = g.build(k, &self.hcopy, &mut out);
            if n > 0 {
                // SAFETY: die Ansicht lebt nur für diesen Aufruf, dazwischen wird kein Rust-Speicher angelegt
                unsafe {
                    gl.buffer_sub_data_with_i32_and_array_buffer_view(
                        GL::ELEMENT_ARRAY_BUFFER,
                        g.start[k] as i32 * 4,
                        &js_sys::Uint32Array::view(&out),
                    )
                };
            }
        }
        let r = g.ranges();
        self.scratch = out;
        self.chunks = Some(g);
        r
    }

    /// n Nummern einer Kachel ab Platz start schreiben
    pub fn index_put(&mut self, start: i32, data: &js_sys::Uint32Array, n: u32) {
        let gl = &self.gl;
        gl.bind_vertex_array(Some(&self.vao));
        gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, self.index.as_ref());
        gl.buffer_sub_data_with_i32_and_array_buffer_view_and_src_offset_and_length(
            GL::ELEMENT_ARRAY_BUFFER,
            start * 4,
            data,
            0,
            n,
        );
    }

    fn mesh_vao(
        &self,
        data: &js_sys::Float32Array,
    ) -> Option<(WebGlVertexArrayObject, WebGlBuffer)> {
        let gl = &self.gl;
        let vao = gl.create_vertex_array()?;
        let buf = gl.create_buffer()?;
        gl.bind_vertex_array(Some(&vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&buf));
        gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, data, GL::STATIC_DRAW);
        for (name, size, off) in [("a_p", 3, 0), ("a_n", 3, 12), ("a_c", 4, 24)] {
            let l = gl.get_attrib_location(&self.mesh, name);
            if l >= 0 {
                gl.enable_vertex_attrib_array(l as u32);
                gl.vertex_attrib_pointer_with_i32(l as u32, size, GL::FLOAT, false, 40, off);
            }
        }
        gl.bind_vertex_array(None);
        Some((vao, buf))
    }

    fn drop_vao(&mut self, which: bool) {
        let v = if which {
            self.tool_vao.take()
        } else {
            self.env_vao.take()
        };
        if let Some((a, b)) = v {
            self.gl.delete_vertex_array(Some(&a));
            self.gl.delete_buffer(Some(&b));
        }
    }

    /// Werkzeug: je Ecke 10 Zahlen (Lage, Normale, Farbe); erst solid, dann ghost, dann Strahl (Anzahl Ecken)
    pub fn tool_mesh(&mut self, data: &js_sys::Float32Array, solid: i32, ghost: i32, beam: i32) {
        self.drop_vao(true);
        self.tool_vao = self.mesh_vao(data);
        self.tool_n = [solid, ghost, beam];
    }

    /// Maschine drumherum: alle Teile in einem Netz, parts = {"bed": [Anfang, Anzahl], …} in Ecken
    pub fn env_mesh(&mut self, data: &js_sys::Float32Array, parts: &str) {
        self.drop_vao(false);
        self.env_vao = self.mesh_vao(data);
        self.env_parts = serde_json::from_str(parts).unwrap_or_default();
    }

    fn camera(&self, mesh: bool, f: &Frame) {
        let gl = &self.gl;
        let l = if mesh { &self.mloc } else { &self.sloc };
        gl.uniform2f(l.get("u_size"), f.w as f32, f.h as f32);
        gl.uniform2f(l.get("u_origin"), f.ox as f32, f.oy as f32);
        gl.uniform3f(
            l.get("u_center"),
            f.center[0] as f32,
            f.center[1] as f32,
            f.center[2] as f32,
        );
        gl.uniform4f(
            l.get("u_rot"),
            f.yaw.cos() as f32,
            f.yaw.sin() as f32,
            f.pitch.cos() as f32,
            f.pitch.sin() as f32,
        );
        gl.uniform1f(l.get("u_scale"), f.scale as f32);
        // Tiefe auf −1…1: alles bis zur Spindel und weit darüber passt hinein
        let ext = (f.nx as f64 * f.cell).hypot(f.ny as f64 * f.cell)
            + (f.center[0] - f.x0).hypot(f.center[1] - f.y0)
            + 600.0;
        gl.uniform1f(l.get("u_dscale"), (1.0 / ext) as f32);
    }

    fn draw_env(&self, name: &str, at: [f64; 3], turn: [f64; 3]) {
        let Some(&(s, n)) = self.env_parts.get(name) else {
            return;
        };
        if n == 0 {
            return;
        }
        let gl = &self.gl;
        gl.uniform3f(
            self.mloc.get("u_at"),
            at[0] as f32,
            at[1] as f32,
            at[2] as f32,
        );
        gl.uniform3f(
            self.mloc.get("u_turn"),
            turn[0] as f32,
            turn[1] as f32,
            turn[2] as f32,
        );
        gl.draw_arrays(GL::TRIANGLES, s, n);
    }

    /// Material, Werkzeug und Maschine zeichnen. ranges = Anfang/Anzahl der Nummern je Stück der Oberfläche.
    /// false = Fehler (simView zeichnet dann ohne Material)
    pub fn render(&mut self, frame: &str, ranges: &[u32]) -> bool {
        let Ok(f) = serde_json::from_str::<Frame>(frame) else {
            return false;
        };
        if self.gl.is_context_lost() || self.heights.is_none() {
            return false;
        }
        // Fräse: Ränder glätten (Laser/Plasma haben keine Stufen); geht das Kanten-Bild nicht, ohne Glätten
        let smooth = f.kind == 0 && self.edge_pass(f.nx, f.ny, f.t, f.cell, f.cyl.is_some());
        let pw = (f.w * f.dpr).round().max(1.0) as u32;
        let ph = (f.h * f.dpr).round().max(1.0) as u32;
        if self.canvas.width() != pw || self.canvas.height() != ph {
            self.canvas.set_width(pw);
            self.canvas.set_height(ph);
        }
        let gl = self.gl.clone();
        gl.viewport(0, 0, pw as i32, ph as i32);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear_depth(1.0);
        gl.clear(GL::COLOR_BUFFER_BIT | GL::DEPTH_BUFFER_BIT);
        gl.enable(GL::DEPTH_TEST);
        gl.depth_func(GL::LEQUAL);
        gl.disable(GL::BLEND);
        gl.depth_mask(true);

        // ---- Rohteil ----
        gl.use_program(Some(&self.stock));
        gl.bind_vertex_array(Some(&self.vao));
        gl.active_texture(GL::TEXTURE0);
        gl.bind_texture(GL::TEXTURE_2D, self.heights.as_ref());
        gl.active_texture(GL::TEXTURE1);
        gl.bind_texture(GL::TEXTURE_2D, self.look.as_ref());
        // Kanten-Bild (ohne Glätten liest der Shader es nicht, u_edge = 0)
        gl.active_texture(GL::TEXTURE2);
        gl.bind_texture(
            GL::TEXTURE_2D,
            if smooth {
                self.edge.as_ref().map(|e| &e.tex[1])
            } else {
                None
            },
        );
        gl.active_texture(GL::TEXTURE0);
        self.camera(false, &f);
        let l = &self.sloc;
        let v3 =
            |n: &str, c: [f64; 3]| gl.uniform3f(l.get(n), c[0] as f32, c[1] as f32, c[2] as f32);
        gl.uniform1i(l.get("u_h"), 0);
        gl.uniform2i(l.get("u_n"), f.nx, f.ny);
        gl.uniform3f(l.get("u_grid"), f.x0 as f32, f.y0 as f32, f.cell as f32);
        gl.uniform1f(l.get("u_T"), f.t as f32);
        gl.uniform1i(l.get("u_tex"), 1);
        v3("u_base", f.look.base);
        v3("u_core", f.look.core);
        v3("u_burn", f.look.burn);
        v3("u_layers", f.look.layers);
        gl.uniform1f(l.get("u_ply"), f.look.ply as f32);
        gl.uniform1f(l.get("u_darken"), f.look.darken as f32);
        gl.uniform1f(l.get("u_gloss"), f.look.gloss as f32);
        gl.uniform1i(l.get("u_off"), 2);
        gl.uniform1i(l.get("u_edge"), if smooth { 1 } else { 0 });
        let sp = f.pitch.sin();
        v3(
            "u_view",
            [-sp * f.yaw.sin(), -sp * f.yaw.cos(), f.pitch.cos()],
        );
        gl.uniform1i(l.get("u_kind"), if f.kind == 0 { 0 } else { 1 });
        gl.uniform1f(l.get("u_cut"), f.cut as f32);
        gl.uniform1f(l.get("u_plasma"), if f.kind == 2 { 1.0 } else { 0.0 });
        let (cr, ay) = f
            .cyl
            .as_ref()
            .map(|c| (c.r, if c.along_y { 1.0 } else { 0.0 }))
            .unwrap_or((0.0, 0.0));
        gl.uniform2f(l.get("u_cyl"), cr as f32, ay as f32);
        gl.uniform1f(l.get("u_cylR"), cr as f32);
        if let Some(c) = &f.cyl {
            gl.uniform1i(l.get("u_body"), c.body);
            gl.uniform1f(l.get("u_per"), c.per as f32);
            gl.uniform4f(
                l.get("u_rev"),
                c.rev[0] as f32,
                c.rev[1] as f32,
                c.rev[2] as f32,
                c.rev[3] as f32,
            );
            gl.uniform1i(l.get("u_nf"), (c.faces.len() / 4) as i32);
            if !c.faces.is_empty() {
                gl.uniform4fv_with_f32_array(l.get("u_face"), &c.faces);
            }
        }
        // Drehachse: Teil so drehen, dass die Arbeitsstelle oben liegt; Werkzeug dann senkrecht darüber
        let mut tool = f.tool.as_ref().map(|t| (t.x, t.y, t.z));
        let mut spin = 0.0;
        if let (Some(c), Some((tx, ty, tz))) = (&f.cyl, tool) {
            let q = if c.along_y { -tx } else { ty };
            let zr = tz + c.r;
            let along = if c.along_y { ty } else { tx };
            if let Some(s0) = f.spin_now {
                spin = s0;
                let (cs, sn) = (spin.cos(), spin.sin());
                let my = q * cs - zr * sn;
                let mz = q * sn + zr * cs;
                tool = Some(if c.along_y {
                    (-my, along, mz - c.r)
                } else {
                    (along, my, mz - c.r)
                });
            } else {
                spin = q.atan2(zr);
                let d = q.hypot(zr) - c.r;
                tool = Some(if c.along_y {
                    (0.0, along, d)
                } else {
                    (along, 0.0, d)
                });
            }
        }
        gl.uniform1f(l.get("u_spin"), spin as f32);
        gl.uniform1i(l.get("u_side"), 0);
        for q in ranges.chunks_exact(2) {
            gl.draw_elements_with_i32(
                GL::TRIANGLES,
                q[1] as i32,
                GL::UNSIGNED_INT,
                (q[0] * 4) as i32,
            );
        }
        let sides: &[i32] = if f.cyl.is_some() {
            &[3, 4]
        } else {
            &[1, 2, 3, 4]
        };
        for &s in sides {
            gl.uniform1i(l.get("u_side"), s);
            let n = if f.cyl.is_some() {
                f.ny
            } else if s <= 2 {
                f.nx - 1
            } else {
                f.ny - 1
            };
            gl.draw_arrays_instanced(GL::TRIANGLES, 0, 6, n);
        }

        // ---- Maschine drumherum (fester Teil) ----
        let env = f.env && self.env_vao.is_some();
        if env {
            gl.use_program(Some(&self.mesh));
            gl.bind_vertex_array(self.env_vao.as_ref().map(|v| &v.0));
            self.camera(true, &f);
            gl.uniform2f(self.mloc.get("u_zmap"), 0.0, 1.0);
            gl.uniform1f(self.mloc.get("u_spinA"), 0.0);
            if let Some(c) = &f.cyl {
                let ax = [0.0, 0.0, -c.r];
                let y = if c.along_y { 1.0 } else { 0.0 };
                self.draw_env("fixed", ax, [1.0, 0.0, y]);
                self.draw_env("chuck", ax, [spin.cos(), spin.sin(), y]);
            } else {
                self.draw_env("bed", [0.0; 3], [1.0, 0.0, 0.0]);
            }
        }

        // ---- Werkzeug ----
        if let (Some(t), Some((tx, ty, tz)), Some((vao, _))) = (&f.tool, tool, &self.tool_vao) {
            gl.use_program(Some(&self.mesh));
            gl.bind_vertex_array(Some(vao));
            self.camera(true, &f);
            let m = &self.mloc;
            gl.uniform3f(m.get("u_at"), tx as f32, ty as f32, tz as f32);
            gl.uniform3f(m.get("u_turn"), 1.0, 0.0, 0.0);
            gl.uniform2f(m.get("u_zmap"), 0.0, 1.0);
            // Fräser dreht sich, solange die Simulation läuft: nur fürs Auge, gut 1 Umdrehung je Sekunde (M3)
            if t.kind == 0 && t.spin {
                let dt = ((f.now - self.spin_at) / 1000.0).min(0.1);
                self.spin_a = (self.spin_a - dt * 2.0 * PI * 1.2) % (2.0 * PI);
            }
            self.spin_at = f.now;
            gl.uniform1f(
                m.get("u_spinA"),
                if t.kind == 0 { self.spin_a as f32 } else { 0.0 },
            );
            let [solid, ghost, beam] = self.tool_n;
            gl.draw_arrays(GL::TRIANGLES, 0, solid);
            gl.uniform1f(m.get("u_spinA"), 0.0);
            gl.enable(GL::BLEND);
            gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);
            gl.depth_mask(false);
            // Strahl / Lichtbogen: von der Oberfläche (Abstand = Höhe der Spitze) bis zur Düse
            if t.on && beam > 0 {
                let zs = -tz.max(0.0);
                let ze = if t.kind == 1 { LASER_FOCUS } else { 0.0 };
                if ze - zs > 0.05 {
                    gl.uniform2f(m.get("u_zmap"), zs as f32, (ze - zs) as f32);
                    gl.draw_arrays(GL::TRIANGLES, solid + ghost, beam);
                    gl.uniform2f(m.get("u_zmap"), 0.0, 1.0);
                }
            }
            gl.draw_arrays(GL::TRIANGLES, solid, ghost);
            gl.depth_mask(true);
            gl.disable(GL::BLEND);
        }
        // halb durchsichtig: Spannpratzen, Portal und Schlitten (zuletzt, ohne Tiefenpuffer zu ändern)
        if env && f.cyl.is_none() {
            gl.use_program(Some(&self.mesh));
            gl.bind_vertex_array(self.env_vao.as_ref().map(|v| &v.0));
            self.camera(true, &f);
            gl.uniform2f(self.mloc.get("u_zmap"), 0.0, 1.0);
            gl.uniform1f(self.mloc.get("u_spinA"), 0.0);
            gl.enable(GL::BLEND);
            gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);
            gl.depth_mask(false);
            self.draw_env("clamps", [0.0; 3], [1.0, 0.0, 0.0]);
            if let Some((tx, ty, tz)) = tool {
                self.draw_env("carriage", [tx, ty, tz.max(0.0)], [1.0, 0.0, 0.0]);
                self.draw_env("gantry", [0.0, ty, 0.0], [1.0, 0.0, 0.0]);
            }
            gl.depth_mask(true);
            gl.disable(GL::BLEND);
        }
        gl.bind_vertex_array(None);
        true
    }

    /// Grafikkarten-Speicher freigeben (Simulation zu)
    pub fn destroy(&mut self) {
        let gl = self.gl.clone();
        if let Some(t) = self.heights.take() {
            gl.delete_texture(Some(&t));
        }
        if let Some(t) = self.look.take() {
            gl.delete_texture(Some(&t));
        }
        if let Some(b) = self.index.take() {
            gl.delete_buffer(Some(&b));
        }
        self.drop_vao(true);
        self.drop_vao(false);
        self.edge_drop();
        if let Ok(Some(ext)) = gl.get_extension("WEBGL_lose_context") {
            if let Ok(f) = js_sys::Reflect::get(&ext, &"loseContext".into()) {
                if let Ok(f) = f.dyn_into::<js_sys::Function>() {
                    let _ = f.call0(&ext);
                }
            }
        }
    }
}
