//! MASCHINEN-PROFILE für den Maschinen-Assistenten (früher src/machines/profiles.ts)
//!
//! Jedes Profil stellt ein: Maschinenart (Fräse/Laser/Plasma/Plotter/Drehbank), Arbeitsfläche, Z-Hub, Baudrate,
//! S-Max ($30), M4 dynamisch und den Nullpunkt. Jeder Eintrag steht hier als fertiges JSON (alle Werte schon
//! eingesetzt); den Befehl `table` {name: "profiles" | "brands"} liefert src/machines/profiles.ts ans Fenster.
//!
//! support:
//!   "ok"    – GRBL, läuft direkt
//!   "check" – GRBL bzw. GRBL-ähnlich, sollte laufen; Werte sind Herstellerangaben → bitte prüfen
//!   "later" – eigenes Protokoll, Unterstützung geplant (entwerfen + G-Code speichern geht)
//!   "no"    – kann (noch) nicht angesteuert werden
//!
//! protocol: "grbl" (Standard), "marlin", "ruida" (CO₂-Steuerung, Netzwerk/USB, siehe ruida.rs) oder "k40"
//!
//! Maße sind Herstellerangaben. Wer Endschalter hat, holt die echten Werte mit „Bett von Maschine übernehmen“ ($130/$131).
//!
//! Felder: id, brand (Schlüssel in BRANDS), model | modelKey (Übersetzungs-Schlüssel), kind, w/h (Arbeitsfläche in mm),
//! z (Z-Hub in mm, nur Fräse), baud, sMax, dynamic (M4, Laser), origin, support, grbl ($$-Werte dürfen geschrieben werden),
//! protocol, net (Standard-Adresse fürs Netzwerk, z. B. xTool F1: 172.25.3.1:8780), action ("flash-grbl": Knopf im Assistenten),
//! board (K40: Board-Typ für die Geschwindigkeits-Codes), notes (Übersetzungs-Schlüssel), src (Quelle der Maße),
//! plotter ({kind: "cut"|"pen", format: "hpgl"|"gcode"}: Einstellung des Plotter-Abschnitts bei diesem Profil).
//!
//! Basiswerte, die die Einträge im TypeScript mit "..." eingesetzt hatten (hier in jedem Eintrag ausgeschrieben):
//!   L  Laser (GRBL):  baud 115200, sMax 1000, dynamic true,  origin bottom-left
//!   R  Ruida:         baud 115200, sMax 1000, dynamic false, origin top-right (Nullpunkt meist hinten rechts; M3, Ruida regelt Ecken selbst über die Min-Leistung)
//!   MA Marlin:        baud 115200, sMax 255,  dynamic false, origin bottom-left (Laser-Leistung meist S 0–255 (LASER_FEATURE), konstante Leistung (M3))
//!   K  K40 Original-Board: baud 115200, sMax 1000, dynamic false, origin top-left (Nullpunkt oben links, Leistung am Poti, S wird nicht benutzt)
//!   M  Fräse u. a.:   baud 115200, sMax 1000, dynamic false, origin bottom-left
//!   CUT Schneideplotter: plotter {kind "cut", format "hpgl"} (HPGL-Datei, per USB geschickt – plotter.rs / plotsend.rs)
//! Quellen-Adressen, die mehrere Einträge teilen (SRC_*): als Text in jedem Eintrag (src).

/// Hersteller-Liste des Assistenten (id, name | nameKey, icon)
const BRANDS: &[&str] = &[
    r##"{"id":"custom","nameKey":"mw.brand.custom","icon":"🧩"}"##,
    r##"{"id":"xtool","name":"xTool","icon":"🔦"}"##,
    r##"{"id":"sculpfun","name":"Sculpfun","icon":"🔦"}"##,
    r##"{"id":"atomstack","name":"Atomstack","icon":"🔦"}"##,
    r##"{"id":"ortur","name":"Ortur","icon":"🔦"}"##,
    r##"{"id":"creality","name":"Creality Falcon","icon":"🔦"}"##,
    r##"{"id":"twotrees","name":"Two Trees","icon":"🔦"}"##,
    r##"{"id":"co2","nameKey":"mw.brand.co2","icon":"🔥"}"##,
    r##"{"id":"creality3d","nameKey":"mw.brand.creality3d","icon":"🖨️"}"##,
    r##"{"id":"anycubic","nameKey":"mw.brand.anycubic","icon":"🖨️"}"##,
    r##"{"id":"v1e","name":"V1 Engineering (MPCNC / LowRider)","icon":"🛠️"}"##,
    r##"{"id":"genmitsu","name":"Genmitsu (SainSmart)","icon":"🛠️"}"##,
    r##"{"id":"china","nameKey":"mw.brand.china","icon":"🛠️"}"##,
    r##"{"id":"proxxon","nameKey":"mw.brand.proxxon","icon":"🛠️"}"##,
    r##"{"id":"estlcam","nameKey":"mw.brand.estlcam","icon":"🔁"}"##,
    r##"{"id":"vevor","name":"VEVOR","icon":"✂️"}"##,
    r##"{"id":"uscutter","name":"USCutter","icon":"✂️"}"##,
    r##"{"id":"graphtec","name":"Graphtec","icon":"✂️"}"##,
    // (Plasma: bisher nur „Eigene“ – fertige Tische mit offenem Protokoll kommen dazu, sobald es welche gibt)
];

/// Die Profile, in der Reihenfolge der Liste
const PROFILES: &[&str] = &[
    // ---------------- Eigene ----------------
    r##"{"id":"custom-laser","brand":"custom","modelKey":"mw.m.customLaser","kind":"laser","w":400,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"ok","grbl":true,"notes":["mw.note.custom"]}"##,
    r##"{"id":"custom-mill","brand":"custom","modelKey":"mw.m.customMill","kind":"mill","w":300,"h":300,"z":50,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"ok","grbl":true,"notes":["mw.note.custom"]}"##,
    r##"{"id":"custom-plasma","brand":"custom","modelKey":"mw.m.customPlasma","kind":"plasma","w":1250,"h":1250,"z":80,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"ok","grbl":true,"notes":["mw.note.plasma","mw.note.custom"]}"##,
    // Plotter (plotter.rs): cutting plotter = HPGL file (.plt), sent over USB (plotsend.rs) or with the plotter's own program; pen plotter = G-code (GRBL).
    // NOT tried on a real plotter yet
    r##"{"id":"custom-cutter","brand":"custom","modelKey":"mw.m.customCutter","kind":"plotter","w":600,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.cutter","mw.note.custom"],"plotter":{"kind":"cut","format":"hpgl"}}"##,
    r##"{"id":"custom-penplotter","brand":"custom","modelKey":"mw.m.customPenPlotter","kind":"plotter","w":300,"h":200,"z":10,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":true,"notes":["mw.note.penPlotter","mw.note.custom"],"plotter":{"kind":"pen","format":"gcode"}}"##,
    r##"{"id":"custom-lathe","brand":"custom","modelKey":"mw.m.customLathe","kind":"lathe","w":300,"h":100,"baud":115200,"sMax":3000,"dynamic":false,"origin":"bottom-left","support":"ok","grbl":true,"notes":["mw.note.lathe","mw.note.custom"]}"##,
    r##"{"id":"mks-dlc32","brand":"custom","modelKey":"mw.m.dlc32","kind":"laser","w":400,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"ok","grbl":true,"notes":["mw.note.dlc32","mw.note.custom"]}"##,
    // BTT Rodent (router board, FluidNC): settings live in config.yaml, so CNC Craft writes no $$ values (grbl: false).
    // Bed/Z like "own mill" (BTT's rodent.yaml only has 300 mm placeholders). Not tested on a real board -> "check".
    r##"{"id":"btt-rodent","brand":"custom","modelKey":"mw.m.rodent","kind":"mill","w":300,"h":300,"z":50,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.rodent"],"src":"https://github.com/bigtreetech/Rodent"}"##,
    // Arduino Nano + CNC Shield V4 (GRBL 1.1h, flashed by CNC Craft) and OpenBuilds BlackBox X32 (grblHAL) – board profiles, bed like "own"
    r##"{"id":"nano-shield-v4","brand":"custom","modelKey":"mw.m.nanoV4","kind":"laser","w":400,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"ok","grbl":true,"action":"flash-grbl","notes":["mw.note.nanoV4","mw.note.custom"]}"##,
    r##"{"id":"openbuilds-bbx32","brand":"custom","modelKey":"mw.m.bbx32","kind":"mill","w":300,"h":300,"z":50,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":true,"notes":["mw.note.bbx32","mw.note.custom"],"src":"https://github.com/OpenBuilds/OpenBuilds-CONTROL"}"##,
    r##"{"id":"openbuilds-bb4x","brand":"custom","modelKey":"mw.m.bb4x","kind":"mill","w":300,"h":300,"z":50,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":true,"notes":["mw.note.bb4x","mw.note.custom"],"src":"https://github.com/OpenBuilds/OpenBuilds-CONTROL"}"##,
    r##"{"id":"sienci-slb","brand":"custom","modelKey":"mw.m.slb","kind":"mill","w":300,"h":300,"z":50,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":true,"notes":["mw.note.slb","mw.note.custom"],"src":"https://resources.sienci.com/view/slb-manual/"}"##,

    // ---------------- Cutting plotters (HPGL) ----------------
    // w = largest cutting width the maker states (smaller than the foil width the model is named after), h = length of the
    // drawing area: roll media, no maker value -> 1000 mm like "own cutting plotter". Baud 9600 = only a start value (the
    // makers state none; it is set on the plotter's display; a USB printer connection needs none). NOT tried except one
    // VEVOR of unknown size (Andreas: shows up as USB printer 0483:5750, cuts our HPGL) -> "check".
    r##"{"id":"vevor-14","brand":"vevor","model":"14\" / 375 mm (KI-375A)","kind":"plotter","w":285,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.vevorCut","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://eur.vevor.com/vinyl-cutter-c_11151/vevor-14in-vinyl-cutter-machine-vinyl-plotter-lcd-display-with-signcut-software-p_010287667313"}"##,
    r##"{"id":"vevor-28","brand":"vevor","model":"28\" / 720 mm","kind":"plotter","w":630,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.vevorCut","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://eur.vevor.com/vinyl-cutter-c_11151/vevor-28in-vinyl-cutter-machine-floor-stand-vinly-plotter-tool-kit-signmaster-p_010711768432"}"##,
    r##"{"id":"vevor-34","brand":"vevor","model":"34\" / 870 mm","kind":"plotter","w":780,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.vevorCut","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://eur.vevor.com/vinyl-cutter-c_11151/vevor-34in-vinyl-cutter-machine-floor-stand-vinly-plotter-tool-kit-signmaster-p_010849694283"}"##,
    r##"{"id":"vevor-53","brand":"vevor","model":"53\" / 1350 mm","kind":"plotter","w":1260,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.vevorCut","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://www.vevor.ca/vinyl-cutter-c_11151/vinyl-cutter-plotter-53-with-3-blades-and-signmaster-software-for-sign-making-p_010154197541"}"##,
    // USCutter MH: cut widths 10/24/31/50 in, max length 96 in, USB + RS-232 (USCutter page); HPGL not stated by USCutter
    r##"{"id":"uscutter-mh14","brand":"uscutter","model":"MH 14\"","kind":"plotter","w":254,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.uscutterMh","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://www.uscutter.com/14-inch-MH-Craft-Vinyl-Cutter"}"##,
    r##"{"id":"uscutter-mh721","brand":"uscutter","model":"MH 721 (28\")","kind":"plotter","w":610,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.uscutterMh","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://www.uscutter.com/14-inch-MH-Craft-Vinyl-Cutter"}"##,
    r##"{"id":"uscutter-mh871","brand":"uscutter","model":"MH 871 (34\")","kind":"plotter","w":787,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.uscutterMh","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://www.uscutter.com/14-inch-MH-Craft-Vinyl-Cutter"}"##,
    r##"{"id":"uscutter-mh1351","brand":"uscutter","model":"MH 1351 (53\")","kind":"plotter","w":1270,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.uscutterMh","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://www.uscutter.com/14-inch-MH-Craft-Vinyl-Cutter"}"##,
    // Graphtec CE7000: HP-GL besides GP-GL (spec sheet), USB 2.0 + Ethernet, no RS-232; cut widths 15/24/50 in
    r##"{"id":"graphtec-ce7000-40","brand":"graphtec","model":"CE7000-40","kind":"plotter","w":381,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.graphtec","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://cdn.shopify.com/s/files/1/2636/4748/files/CE7000-SpecSheet.pdf"}"##,
    r##"{"id":"graphtec-ce7000-60","brand":"graphtec","model":"CE7000-60","kind":"plotter","w":610,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.graphtec","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://cdn.shopify.com/s/files/1/2636/4748/files/CE7000-SpecSheet.pdf"}"##,
    r##"{"id":"graphtec-ce7000-130","brand":"graphtec","model":"CE7000-130","kind":"plotter","w":1270,"h":1000,"baud":9600,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.graphtec","mw.note.cutter"],"plotter":{"kind":"cut","format":"hpgl"},"src":"https://cdn.shopify.com/s/files/1/2636/4748/files/CE7000-SpecSheet.pdf"}"##,

    // ---------------- xTool ----------------
    r##"{"id":"xtool-d1","brand":"xtool","model":"D1 (5 W / 10 W)","kind":"laser","w":432,"h":406,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.xtoolUsb"],"src":"https://www.atomm.com/blog/2535-what-is-xtool-d1"}"##,
    r##"{"id":"xtool-d1pro","brand":"xtool","model":"D1 Pro (5 / 10 / 20 / 40 W)","kind":"laser","w":430,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.xtoolUsb"],"src":"https://www.atomm.com/blog/2535-what-is-xtool-d1"}"##,
    r##"{"id":"xtool-s1-40","brand":"xtool","model":"S1 40 W","kind":"laser","w":498,"h":319,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.xtoolS1","mw.note.xtoolUsb"],"src":"https://uk.xtool.com/products/xtool-s1-laser-cutter"}"##,
    r##"{"id":"xtool-s1","brand":"xtool","model":"S1 10 W / 20 W / 2 W IR","kind":"laser","w":498,"h":330,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":false,"notes":["mw.note.xtoolS1","mw.note.xtoolUsb"],"src":"https://uk.xtool.com/products/xtool-s1-laser-cutter"}"##,
    r##"{"id":"xtool-f1","brand":"xtool","model":"F1 / F1 Lite / F1 Ultra (USB-Netzwerk)","kind":"laser","w":115,"h":115,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":false,"net":"172.25.3.1:8780","notes":["mw.note.xtoolF1"],"src":"https://forum.lightburnsoftware.com/t/xtool-f1-usb-connection-waiting-for-connection-port-8780-refused-detailed-diagnostics-included/189713"}"##,
    r##"{"id":"xtool-net","brand":"xtool","modelKey":"mw.m.xtoolNet","kind":"laser","w":400,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"no","grbl":false,"notes":["mw.note.xtoolNet"]}"##,

    // ---------------- Sculpfun ----------------
    r##"{"id":"sculpfun-s9","brand":"sculpfun","model":"S9","kind":"laser","w":410,"h":420,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true}"##,
    r##"{"id":"sculpfun-s10","brand":"sculpfun","model":"S10","kind":"laser","w":410,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true}"##,
    r##"{"id":"sculpfun-s30","brand":"sculpfun","model":"S30 / S30 Pro / S30 Pro Max","kind":"laser","w":410,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true,"src":"https://www.generation-nt.com/actualites/graveur-laser-ortur-master-3-creality-falcon2-22w-sculpfun-s30-pro-max-2036686/amp"}"##,

    // ---------------- Atomstack ----------------
    r##"{"id":"atomstack-a5pro","brand":"atomstack","model":"A5 Pro / X7 Pro","kind":"laser","w":410,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true}"##,
    r##"{"id":"atomstack-a10pro-v2","brand":"atomstack","model":"A10 Pro V2","kind":"laser","w":400,"h":365,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true,"src":"https://atomstack.com/products/atomstack-a5-pro"}"##,
    r##"{"id":"atomstack-x20pro","brand":"atomstack","model":"A20 Pro / X20 Pro / S20 Pro","kind":"laser","w":400,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true}"##,

    // ---------------- Ortur ----------------
    r##"{"id":"ortur-lm2pro","brand":"ortur","model":"Laser Master 2 / 2 Pro (S2)","kind":"laser","w":400,"h":430,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true}"##,
    r##"{"id":"ortur-lm3","brand":"ortur","model":"Laser Master 3","kind":"laser","w":400,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true,"src":"https://www.generation-nt.com/actualites/graveur-laser-ortur-master-3-creality-falcon2-22w-sculpfun-s30-pro-max-2036686/amp"}"##,

    // ---------------- Creality ----------------
    r##"{"id":"falcon","brand":"creality","model":"Falcon 5 W / 10 W","kind":"laser","w":400,"h":415,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true}"##,
    r##"{"id":"falcon2","brand":"creality","model":"Falcon2 12 / 22 / 40 W","kind":"laser","w":400,"h":415,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true,"src":"https://www.generation-nt.com/actualites/graveur-laser-ortur-master-3-creality-falcon2-22w-sculpfun-s30-pro-max-2036686/amp"}"##,

    // ---------------- Two Trees ----------------
    r##"{"id":"tts55","brand":"twotrees","model":"TTS-55 / TTS-10","kind":"laser","w":300,"h":300,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"check","grbl":true}"##,

    // ---------------- CO₂ ----------------
    r##"{"id":"k40-grbl","brand":"co2","modelKey":"mw.m.k40grbl","kind":"laser","w":300,"h":200,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"ok","grbl":true,"notes":["mw.note.k40grbl"]}"##,
    r##"{"id":"co2-ruida","brand":"co2","modelKey":"mw.m.ruida","kind":"laser","w":600,"h":400,"baud":115200,"sMax":1000,"dynamic":false,"origin":"top-right","support":"check","grbl":false,"protocol":"ruida","notes":["mw.note.ruida"]}"##,
    r##"{"id":"co2-ruida-6040","brand":"co2","model":"6040 · Ruida","kind":"laser","w":600,"h":400,"baud":115200,"sMax":1000,"dynamic":false,"origin":"top-right","support":"check","grbl":false,"protocol":"ruida","notes":["mw.note.ruida"]}"##,
    r##"{"id":"co2-ruida-9060","brand":"co2","model":"9060 · Ruida","kind":"laser","w":900,"h":600,"baud":115200,"sMax":1000,"dynamic":false,"origin":"top-right","support":"check","grbl":false,"protocol":"ruida","notes":["mw.note.ruida"]}"##,
    r##"{"id":"co2-ruida-1390","brand":"co2","model":"1390 · Ruida","kind":"laser","w":1300,"h":900,"baud":115200,"sMax":1000,"dynamic":false,"origin":"top-right","support":"check","grbl":false,"protocol":"ruida","notes":["mw.note.ruida"]}"##,
    r##"{"id":"k40-m2nano","brand":"co2","modelKey":"mw.m.k40","kind":"laser","w":300,"h":200,"baud":115200,"sMax":1000,"dynamic":false,"origin":"top-left","support":"check","grbl":false,"protocol":"k40","board":"M2","notes":["mw.note.k40","mw.note.k40driver"]}"##,
    r##"{"id":"co2-trocen","brand":"co2","modelKey":"mw.m.trocen","kind":"laser","w":600,"h":400,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"no","grbl":false,"notes":["mw.note.trocen"]}"##,

    // ---------------- 3D-Drucker mit Marlin (Laser-Modul) ----------------
    r##"{"id":"ender3","brand":"creality3d","model":"Ender-3 / Ender-3 Pro / V2","kind":"laser","w":220,"h":220,"baud":115200,"sMax":255,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"protocol":"marlin","notes":["mw.note.marlinLaser","mw.note.marlin"]}"##,
    r##"{"id":"ender3s1","brand":"creality3d","model":"Ender-3 S1 / S1 Pro","kind":"laser","w":220,"h":220,"baud":115200,"sMax":255,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"protocol":"marlin","notes":["mw.note.marlinLaser","mw.note.marlin"]}"##,
    r##"{"id":"ender5","brand":"creality3d","model":"Ender-5 / Ender-5 Pro","kind":"laser","w":220,"h":220,"baud":115200,"sMax":255,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"protocol":"marlin","notes":["mw.note.marlinLaser","mw.note.marlin"]}"##,
    r##"{"id":"cr10","brand":"creality3d","model":"CR-10 / CR-10 V2","kind":"laser","w":300,"h":300,"baud":115200,"sMax":255,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"protocol":"marlin","notes":["mw.note.marlinLaser","mw.note.marlin"]}"##,
    r##"{"id":"i3mega","brand":"anycubic","model":"i3 Mega / Mega S","kind":"laser","w":210,"h":210,"baud":250000,"sMax":255,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"protocol":"marlin","notes":["mw.note.marlinLaser","mw.note.marlinBaud","mw.note.marlin"]}"##,
    r##"{"id":"kobra","brand":"anycubic","model":"Kobra / Kobra Neo","kind":"laser","w":220,"h":220,"baud":115200,"sMax":255,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"protocol":"marlin","notes":["mw.note.marlinLaser","mw.note.marlin"]}"##,
    r##"{"id":"mpcnc","brand":"v1e","model":"MPCNC (Marlin)","kind":"mill","w":600,"h":600,"z":80,"baud":250000,"sMax":255,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"protocol":"marlin","notes":["mw.note.v1e","mw.note.marlin"]}"##,
    r##"{"id":"lowrider","brand":"v1e","model":"LowRider (Marlin)","kind":"mill","w":1220,"h":2440,"z":80,"baud":250000,"sMax":255,"dynamic":false,"origin":"bottom-left","support":"check","grbl":false,"protocol":"marlin","notes":["mw.note.v1e","mw.note.marlin"]}"##,
    r##"{"id":"custom-marlin","brand":"custom","modelKey":"mw.m.customMarlin","kind":"laser","w":220,"h":220,"baud":115200,"sMax":255,"dynamic":false,"origin":"bottom-left","support":"ok","grbl":false,"protocol":"marlin","notes":["mw.note.marlin","mw.note.custom"]}"##,

    // ---------------- Estlcam-Steuerungen (Arduino) -> GRBL ----------------
    r##"{"id":"estlcam-uno","brand":"estlcam","modelKey":"mw.m.estlcamUno","kind":"mill","w":300,"h":300,"z":60,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"ok","grbl":true,"action":"flash-grbl","notes":["mw.note.estlcam","mw.note.estlcamPins"]}"##,
    r##"{"id":"estlcam-nano","brand":"estlcam","modelKey":"mw.m.estlcamNano","kind":"mill","w":300,"h":300,"z":60,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"ok","grbl":true,"action":"flash-grbl","notes":["mw.note.estlcam","mw.note.estlcamPins"]}"##,
    r##"{"id":"estlcam-uno-laser","brand":"estlcam","modelKey":"mw.m.estlcamUno","kind":"laser","w":300,"h":300,"baud":115200,"sMax":1000,"dynamic":true,"origin":"bottom-left","support":"ok","grbl":true,"action":"flash-grbl","notes":["mw.note.estlcam","mw.note.estlcamPins"]}"##,

    // ---------------- Genmitsu ----------------
    r##"{"id":"genmitsu-3018pro","brand":"genmitsu","model":"3018-PRO","kind":"mill","w":300,"h":180,"z":45,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"ok","grbl":true,"notes":["mw.note.3018"]}"##,
    r##"{"id":"genmitsu-3018prover","brand":"genmitsu","model":"3018-PROVer","kind":"mill","w":300,"h":180,"z":45,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":true,"notes":["mw.note.3018"]}"##,

    // ---------------- China-Fräsen ----------------
    r##"{"id":"cnc3018","brand":"china","model":"CNC 3018","kind":"mill","w":300,"h":180,"z":45,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":true,"notes":["mw.note.3018"]}"##,
    r##"{"id":"cnc2418","brand":"china","model":"CNC 2418","kind":"mill","w":240,"h":180,"z":45,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":true,"notes":["mw.note.3018"]}"##,
    r##"{"id":"cnc1610","brand":"china","model":"CNC 1610","kind":"mill","w":160,"h":100,"z":40,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":true,"notes":["mw.note.3018"]}"##,

    // ---------------- Proxxon ----------------
    r##"{"id":"proxxon-mf70","brand":"proxxon","modelKey":"mw.m.mf70","kind":"mill","w":134,"h":46,"z":80,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"ok","grbl":true,"notes":["mw.note.proxxon"],"src":"https://www.flume.de/en/craft-creative/tools-machines/proxxon/micro-milling-machine-mf-70-proxxon/335844"}"##,
    r##"{"id":"proxxon-ff500","brand":"proxxon","modelKey":"mw.m.ff500","kind":"mill","w":290,"h":100,"z":220,"baud":115200,"sMax":1000,"dynamic":false,"origin":"bottom-left","support":"check","grbl":true,"notes":["mw.note.proxxon"]}"##,

];

fn list(items: &[&str]) -> Result<serde_json::Value, String> {
    items
        .iter()
        .map(|s| serde_json::from_str::<serde_json::Value>(s).map_err(|e| format!("profiles: {e}")))
        .collect::<Result<Vec<_>, _>>()
        .map(serde_json::Value::Array)
}

pub fn profiles() -> Result<serde_json::Value, String> {
    list(PROFILES)
}

pub fn brands() -> Result<serde_json::Value, String> {
    list(BRANDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_parse_and_ids_are_unique() {
        let b = brands().unwrap();
        let p = profiles().unwrap();
        assert_eq!((b.as_array().unwrap().len(), p.as_array().unwrap().len()), (18, 66));
        let mut ids: Vec<&str> = p.as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 66);
        // jedes Profil zeigt auf einen Hersteller, der in der Liste steht
        let brand_ids: Vec<&str> = b.as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap()).collect();
        for x in p.as_array().unwrap() {
            assert!(brand_ids.contains(&x["brand"].as_str().unwrap()), "{}", x["id"]);
        }
    }
}
