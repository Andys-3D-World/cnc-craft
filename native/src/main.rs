//! CNC CRAFT OHNE WEB-ANSICHT – PROBESTÜCK (12.12.2026: weg von Tauri, alles in Rust, die
//! Grafikkarte nutzen). Läuft NEBEN der Tauri-App und wird nicht mit ausgeliefert. Zeigt, wie es ginge:
//! - Fenster und Bedienung mit egui, gezeichnet über wgpu (Metal, DirectX 12, Vulkan) auf der stärksten Grafikkarte
//!   oder einer gewählten (auch eGPU),
//! - das Hauptfenster wie die App (shell.rs, Farben/Schrift/Symbole aus theme.rs und icons.rs): Kopfleiste, Werkzeuge
//!   links, Befehlsleiste, Betten, Verlauf, rechtes Feld; was noch fehlt, ist grau mit Hinweis,
//! - die 2D-Ansicht einer .cncc-Projektdatei auf der Grafikkarte (view2d.rs) mit Auswählen, Verschieben, Zeichnen,
//!   Rückgängig, Kopieren, Drehen, Ausrichten (edit.rs),
//! - ein Fenster der App nachgebaut: der Zahnrad-Generator (gearwin.rs),
//! - „G-Code speichern“ im Reiter Auftrag (jobtab.rs, gcode.rs) für Fräse, Laser, Plasma, Drehbank und Plotter: derselbe G-Code wie die App,
//!   mit Werkzeugen und Einstellungen aus ihrer settings.json (settings.rs, nur gelesen). Was es noch nicht genauso kann
//!   (Bilder als JPEG oder mit Maske; Drehbank und Plotter nur als Datei, nie „Zur Maschine“), gibt keinen G-Code.
//! Rechnungen und Texte kommen unverändert aus der App: src-tauri/src (hier mit #[path] eingebunden) und src/i18n/lang.
//!
//! Start: `npm run native` (oder `cd native && cargo run --release -- [Datei.cncc]`).
//! Messen: `CNC_NATIVE_BENCH=400000 cargo run --release` legt 400 000 Linienstücke an, verschiebt die Ansicht 300 Bilder lang
//! und schreibt die Zeiten in die Konsole.
// Windows: kein schwarzes Konsolen-Fenster hinter dem Programm (im Entwicklungs-Build bleibt es für Meldungen)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// boards.rs (Anschlusspläne) baut große json!-Werte – wie in src-ui/lib.rs
#![recursion_limit = "512"]

// Rechner und Bildschirm wach halten, solange ein Job läuft (wakejob.rs)
#[path = "../../src-tauri/src/awake.rs"]
mod awake;
// Flächen in Dreiecke (Sperrzonen in view2d.rs, Shield-Umriss in wiredraw.rs)
#[path = "../../src-tauri/src/earcut.rs"]
#[allow(dead_code)]
mod earcut;
#[path = "../../src-tauri/src/gcodesim.rs"]
#[allow(dead_code)]
mod gcodesim;
#[path = "../../src-tauri/src/jsmath.rs"]
#[allow(dead_code)]
mod jsmath;
#[path = "../../src-tauri/src/shapes.rs"]
#[allow(dead_code)]
mod shapes;
#[path = "../../src-tauri/src/polyclip.rs"]
#[allow(dead_code)]
mod polyclip;
// Maschine (GRBL-Familie): Verbindung, Job, Stopp wie in der App
#[path = "../../src-tauri/src/machine.rs"]
#[allow(dead_code)]
mod machine;
#[path = "../../src-tauri/src/grbl.rs"]
#[allow(dead_code)]
mod grbl;
#[path = "../../src-tauri/src/checkmode.rs"]
#[allow(dead_code)]
mod checkmode;
#[path = "../../src-tauri/src/serial.rs"]
#[allow(dead_code)]
mod serial;
#[path = "../../src-tauri/src/marlin.rs"]
#[allow(dead_code)]
mod marlin;
#[path = "../../src-tauri/src/ruida.rs"]
#[allow(dead_code)]
mod ruida;
// Marlin, Ruida, K40, 📡-Suche und USB-Suche: Verbindungen und Suchen unverändert aus der App (protos.rs, connfind.rs)
#[path = "../../src-tauri/src/k40.rs"]
#[allow(dead_code)]
mod k40;
#[path = "../../src-tauri/src/usb_k40.rs"]
#[allow(dead_code)]
mod usb_k40;
#[path = "../../src-tauri/src/controller.rs"]
#[allow(dead_code)]
mod controller;
#[path = "../../src-tauri/src/netscan.rs"]
#[allow(dead_code)]
mod netscan;
#[path = "../../src-tauri/src/portscan.rs"]
#[allow(dead_code)]
mod portscan;
mod protos;
mod connfind;
#[cfg(test)]
mod fakeproto;
#[path = "../../src-tauri/src/flash.rs"]
#[allow(dead_code)]
mod flash;
#[path = "../../src-tauri/src/elfimg.rs"]
#[allow(dead_code)]
mod elfimg;
#[path = "../../src-tauri/src/fwzip.rs"]
#[allow(dead_code)]
mod fwzip;
#[path = "../../src-tauri/src/generators.rs"]
#[allow(dead_code)]
mod generators;
#[path = "../../src-tauri/src/geargen.rs"]
#[allow(dead_code)]
mod geargen;
#[path = "../../src-tauri/src/polyoffset.rs"]
#[allow(dead_code)]
mod polyoffset;
#[path = "../../src-tauri/src/boxgen.rs"]
#[allow(dead_code)]
mod boxgen;
#[path = "../../src-tauri/src/boxpattern.rs"]
#[allow(dead_code)]
mod boxpattern;
#[path = "../../src-tauri/src/joints.rs"]
#[allow(dead_code)]
mod joints;
#[path = "../../src-tauri/src/nameconnect.rs"]
#[allow(dead_code)]
mod nameconnect;
#[path = "../../src-tauri/src/seasonshapes.rs"]
#[allow(dead_code)]
mod seasonshapes;
#[path = "../../src-tauri/src/landscape.rs"]
#[allow(dead_code)]
mod landscape;
// Werkstatt & Technik (Scharnier, Verbindung, Maßstab, QR, Puzzle, eigene Teile): Rechnungen aus der App
#[path = "../../src-tauri/src/puzzle.rs"]
#[allow(dead_code)]
mod puzzle;
#[path = "../../src-tauri/src/qrencode.rs"]
#[allow(dead_code)]
mod qrencode;
#[path = "../../src-tauri/src/barcode.rs"]
#[allow(dead_code)]
mod barcode;
#[path = "../../src-tauri/src/parttpl.rs"]
#[allow(dead_code)]
mod parttpl;
#[path = "../../src-tauri/src/calc.rs"]
#[allow(dead_code)]
mod calc;
#[path = "../../src-tauri/src/singleline.rs"]
#[allow(dead_code)]
mod singleline;
#[path = "../../src-tauri/src/gcodelint.rs"]
#[allow(dead_code)]
mod gcodelint;
#[path = "../../src-tauri/src/textwrap.rs"]
#[allow(dead_code)]
mod textwrap;
#[path = "../../src-tauri/src/importdxf.rs"]
#[allow(dead_code)]
mod importdxf;
#[path = "../../src-tauri/src/importsvg.rs"]
#[allow(dead_code)]
mod importsvg;
#[path = "../../src-tauri/src/importplt.rs"]
#[allow(dead_code)]
mod importplt;
#[path = "../../src-tauri/src/ornament.rs"]
#[allow(dead_code)]
mod ornament;
#[path = "../../src-tauri/src/shapebox.rs"]
#[allow(dead_code)]
mod shapebox;
#[path = "../../src-tauri/src/foldbox.rs"]
#[allow(dead_code)]
mod foldbox;
#[path = "../../src-tauri/src/birdhouse.rs"]
#[allow(dead_code)]
mod birdhouse;
#[path = "../../src-tauri/src/candyholder.rs"]
#[allow(dead_code)]
mod candyholder;
// Text-Generatoren (Buchstaben-Stecker, Wortplättchen, Geburtsbuchstabe): Rechnungen aus der App
#[path = "../../src-tauri/src/lettertopper.rs"]
#[allow(dead_code)]
mod lettertopper;
#[path = "../../src-tauri/src/wordtiles.rs"]
#[allow(dead_code)]
mod wordtiles;
#[path = "../../src-tauri/src/birthletter.rs"]
#[allow(dead_code)]
mod birthletter;
// Namen-Generator: Symbole aus der Formen-Bibliothek und die eigenen Namen-Symbole der App
#[path = "../../src-wasm/shapelib.rs"]
#[allow(dead_code)]
mod shapelib;
#[path = "../../src-wasm/nameicons.rs"]
#[allow(dead_code)]
mod nameicons;
#[path = "../../src-tauri/src/slotparts.rs"]
#[allow(dead_code)]
mod slotparts;
// Deko (Schattenbox, Familien-Schmuck, Testkarte): Rechnungen aus der App
#[path = "../../src-tauri/src/shadowbox.rs"]
#[allow(dead_code)]
mod shadowbox;
// Schicht-Anhänger: Rechnung in src-tauri (dort nur getestet)
#[path = "../../src-tauri/src/layerorn.rs"]
mod layerorn;
#[path = "../../src-tauri/src/layerscene.rs"]
mod layerscene;
mod lookscene;
#[path = "../../src-tauri/src/centreline.rs"]
mod centreline;
mod centrecmd;
#[path = "../../src-tauri/src/familydeco.rs"]
#[allow(dead_code)]
mod familydeco;
#[path = "../../src-tauri/src/testcard.rs"]
#[allow(dead_code)]
mod testcard;
#[path = "../../src-ui/themes.rs"]
#[allow(dead_code)]
mod themes;
#[path = "../../src-tauri/src/smallparts.rs"]
#[allow(dead_code)]
mod smallparts;
#[path = "../../src-wasm/icons.rs"]
#[allow(dead_code)]
mod appicons;
#[path = "../../src-wasm/emojimap.rs"]
#[allow(dead_code)]
mod emojimap;
// Texte mit den Symbolen der App statt Emojis
mod emotext;
#[path = "../../src-ui/histkind.rs"]
#[allow(dead_code)]
mod histkind;
// Einlesen von Dateien (Import): dieselben Leser wie die App
#[path = "../../src-tauri/src/importpdf.rs"]
#[allow(dead_code)]
mod importpdf;
#[path = "../../src-wasm/svgdoc.rs"]
#[allow(dead_code)]
mod svgdoc;
#[path = "../../src-wasm/importjoin.rs"]
#[allow(dead_code)]
mod importjoin;
// Teile erkennen (jedes Teil eine Gruppe) wie nach dem Import in der App
#[path = "../../src-tauri/src/trim.rs"]
#[allow(dead_code)]
mod trim;
#[path = "../../src-tauri/src/jobtext.rs"]
#[allow(dead_code)]
mod jobtext;
#[path = "../../src-tauri/src/editmath.rs"]
#[allow(dead_code)]
mod editmath;
// Zeichen-Werkzeuge: Fang (Schnitt, Lot, Tangente), Ecke/Verlängern, Bedingungen lösen
#[path = "../../src-tauri/src/snapgeom.rs"]
#[allow(dead_code)]
mod snapgeom;
#[path = "../../src-tauri/src/sketchsolve.rs"]
#[allow(dead_code)]
mod sketchsolve;
// G-Code (Auftrag-Reiter, gcode.rs): dieselben Rechnungen wie die App – Auftrag bauen, G-Code, Schritte danach
#[path = "../../src-tauri/src/arcfit.rs"]
#[allow(dead_code)]
mod arcfit;
#[path = "../../src-tauri/src/cutdata.rs"]
#[allow(dead_code)]
mod cutdata;
#[path = "../../src-tauri/src/cutorder.rs"]
#[allow(dead_code)]
mod cutorder;
#[path = "../../src-tauri/src/cutplan.rs"]
#[allow(dead_code)]
mod cutplan;
#[path = "../../src-tauri/src/feedadapt.rs"]
#[allow(dead_code)]
mod feedadapt;
#[path = "../../src-tauri/src/gcodefinish.rs"]
#[allow(dead_code)]
mod gcodefinish;
#[path = "../../src-tauri/src/gcodelines.rs"]
#[allow(dead_code)]
mod gcodelines;
#[path = "../../src-tauri/src/inputs.rs"]
#[allow(dead_code)]
mod inputs;
#[path = "../../src-tauri/src/keepout.rs"]
#[allow(dead_code)]
mod keepout;
#[path = "../../src-tauri/src/lasergcode.rs"]
#[allow(dead_code)]
mod lasergcode;
#[path = "../../src-tauri/src/laserjob.rs"]
#[allow(dead_code)]
mod laserjob;
#[path = "../../src-tauri/src/layercuts.rs"]
#[allow(dead_code)]
mod layercuts;
#[path = "../../src-tauri/src/magazine.rs"]
#[allow(dead_code)]
mod magazine;
#[path = "../../src-tauri/src/dragknife.rs"]
mod dragknife;
#[path = "../../src-tauri/src/millgcode.rs"]
#[allow(dead_code)]
mod millgcode;
#[path = "../../src-tauri/src/milljob.rs"]
#[allow(dead_code)]
mod milljob;
#[path = "../../src-tauri/src/milllead.rs"]
#[allow(dead_code)]
mod milllead;
#[path = "../../src-wasm/millmode.rs"]
mod millmode;
#[path = "../../src-tauri/src/onionskin.rs"]
#[allow(dead_code)]
mod onionskin;
#[path = "../../src-tauri/src/pathops.rs"]
#[allow(dead_code)]
mod pathops;
#[path = "../../src-tauri/src/plasmagcode.rs"]
#[allow(dead_code)]
mod plasmagcode;
#[path = "../../src-tauri/src/plasmajob.rs"]
#[allow(dead_code)]
mod plasmajob;
#[path = "../../src-tauri/src/plasmaspot.rs"]
#[allow(dead_code)]
mod plasmaspot;
#[path = "../../src-tauri/src/pocket.rs"]
#[allow(dead_code)]
mod pocket;
#[path = "../../src-tauri/src/pocketlink.rs"]
mod pocketlink;
#[path = "../../src-tauri/src/rotarywrap.rs"]
#[allow(dead_code)]
mod rotarywrap;
#[path = "../../src-tauri/src/fncfg.rs"]
mod fncfg;
#[path = "../../src-tauri/src/fnyaml.rs"]
#[allow(dead_code)]
mod fnyaml;
#[path = "../../src-tauri/src/spindlestart.rs"]
#[allow(dead_code)]
mod spindlestart;
#[path = "../../src-tauri/src/toolgroups.rs"]
mod toolgroups;
#[path = "../../src-tauri/src/startheight.rs"]
#[allow(dead_code)]
mod startheight;
#[path = "../../src-tauri/src/stockgrid.rs"]
#[allow(dead_code)]
mod stockgrid;
#[path = "../../src-tauri/src/twosided.rs"]
#[allow(dead_code)]
mod twosided;
#[path = "../../src-tauri/src/vcarveline.rs"]
#[allow(dead_code)]
mod vcarveline;
#[path = "../../src-tauri/src/vcarve.rs"]
#[allow(dead_code)]
mod vcarve;
// Bearbeiten-Befehle (editcmd.rs): dieselben Rechnungen wie die App
#[path = "../../src-tauri/src/shapeops.rs"]
#[allow(dead_code)]
mod shapeops;
#[path = "../../src-tauri/src/offsetopen.rs"]
#[allow(dead_code)]
mod offsetopen;
#[path = "../../src-tauri/src/layoutops.rs"]
#[allow(dead_code)]
mod layoutops;
#[path = "../../src-tauri/src/editops.rs"]
#[allow(dead_code)]
mod editops;
#[path = "../../src-tauri/src/stencilbridge.rs"]
#[allow(dead_code)]
mod stencilbridge;
// Start im Probestück (run.rs): Bohrzyklen umwandeln, Maschinengrenzen prüfen
#[path = "../../src-tauri/src/cycles.rs"]
#[allow(dead_code)]
mod cycles;
// Job fortsetzen ab einer Zeile (run.rs, runui.rs): Vorspann und Sprungmarken
#[path = "../../src-tauri/src/jobresume.rs"]
#[allow(dead_code)]
mod jobresume;
#[path = "../../src-tauri/src/softlimits.rs"]
#[allow(dead_code)]
mod softlimits;
// Bibliothek (libdata.rs): Drehmeißel, Fusion-360-Bibliotheken, ZIP – dieselben Rechnungen wie die App
#[path = "../../src-tauri/src/lathe.rs"]
#[allow(dead_code)]
mod lathe;
#[path = "../../src-wasm/latheset.rs"]
#[allow(dead_code)]
mod latheset;
// Drehteil in 3D (lathe3d.rs): Materialstand und Netze (lathesim.rs), Futter/Reitstock/Meißel (lathemesh.rs der App)
#[path = "../../src-tauri/src/lathesim.rs"]
#[allow(dead_code)]
mod lathesim;
#[path = "../../src-tauri/src/toolmesh.rs"]
#[allow(dead_code)]
mod toolmesh;
#[path = "../../src-ui/lathemesh.rs"]
#[allow(dead_code)]
mod lathemesh;
mod lathe3d;
#[path = "../../src-tauri/src/fusiontools.rs"]
#[allow(dead_code)]
mod fusiontools;
#[path = "../../src-wasm/zipread.rs"]
#[allow(dead_code)]
mod zipread;
#[path = "../../src-wasm/lathepresets.rs"]
#[allow(dead_code)]
mod lathepresets;
// Einrichten → Anschlüsse (setuptab.rs): Boards und Anschlusspläne der App
#[path = "../../src-ui/boards.rs"]
#[allow(dead_code)]
mod boards;
// Einrichten → Programm, Maschinen-Assistent (progset.rs, machprof.rs, mwizwin.rs): Maschinen-Profile der App
#[path = "../../src-wasm/profiles.rs"]
mod profiles;
mod machprof;
mod mwizwin;
mod progset;
// gespeicherte G-Code-Datei für andere Steuerungen (Post-Prozessor) und die Rückprüfung
#[path = "../../src-tauri/src/postproc.rs"]
#[allow(dead_code)]
mod postproc;
#[path = "../../src-tauri/src/pathcheck.rs"]
#[allow(dead_code)]
mod pathcheck;
#[path = "../../src-wasm/posts.rs"]
#[allow(dead_code)]
mod posts;
#[path = "../../src-tauri/src/toolsplit.rs"]
#[allow(dead_code)]
mod toolsplit;
// Drehachse und zweiseitig fräsen im G-Code
#[path = "../../src-tauri/src/rotarystock.rs"]
#[allow(dead_code)]
mod rotarystock;
#[path = "../../src-tauri/src/twosidedjob.rs"]
#[allow(dead_code)]
mod twosidedjob;

// Bilder (picture.rs): Gravur-Rechnung, Bild-Rechnungen des Fensters und Nachzeichnen wie die App
#[path = "../../src-tauri/src/imgraster.rs"]
#[allow(dead_code)]
mod imgraster;
#[path = "../../src-wasm/imgextra.rs"]
#[allow(dead_code)]
mod imgextra;
// Bild farbig nachzeichnen: jede Farbe eine eigene Form
#[path = "../../src-tauri/src/colortrace.rs"]
mod colortrace;
#[path = "../../src-tauri/src/imagetrace.rs"]
#[allow(dead_code)]
mod imagetrace;

// Bibliothek (libtab.rs): Bild des Fräsers, Belastung, Material-Vorlagen für Laser und Plasma – wie die App
#[path = "../../src-wasm/toolprofile.rs"]
#[allow(dead_code)]
mod toolprofile;
#[cfg(test)]
#[path = "../../src-wasm/toolsvg.rs"]
#[allow(dead_code)]
mod toolsvg;
#[path = "../../src-tauri/src/calcops.rs"]
#[allow(dead_code)]
mod calcops;
#[path = "../../src-tauri/src/heightmap.rs"]
#[allow(dead_code)]
mod heightmap;
#[path = "../../src-tauri/src/rules.rs"]
#[allow(dead_code)]
mod rules;
#[path = "../../src-wasm/laserpresets.rs"]
#[allow(dead_code)]
mod laserpresets;
#[path = "../../src-wasm/plasmapresets.rs"]
#[allow(dead_code)]
mod plasmapresets;
// Relief und 3D-Fräsen, Foto mit dem V-Stichel (reliefcam.rs, photocalc.rs): Rechnungen der App unverändert
#[path = "../../src-tauri/src/surfpat.rs"]
mod surfpat;
#[path = "../../src-tauri/src/samplepics.rs"]
mod samplepics;
#[path = "../../src-tauri/src/relief.rs"]
#[allow(dead_code)]
mod relief;
#[path = "../../src-tauri/src/cam3d.rs"]
#[allow(dead_code)]
mod cam3d;
#[path = "../../src-tauri/src/twoside3d.rs"]
#[allow(dead_code)]
mod twoside3d;
#[path = "../../src-wasm/gcode3d.rs"]
#[allow(dead_code)]
mod gcode3d;
#[path = "../../src-tauri/src/photovcarve.rs"]
#[allow(dead_code)]
mod photovcarve;
#[path = "../../src-wasm/facing.rs"]
#[allow(dead_code)]
mod facing;
mod photocalc;
mod photowin;
mod reliefcam;
mod reliefform;
mod reliefmix;
mod reliefmixwin;
mod reliefwin;
mod rpanel;
// Material/Fräs-Profil auf die Auswahl anwenden (Reiter „Objekt“, wie src-ui/mprofw.rs)
mod mprof;
// Material-Datenbank und eigene Fräs-Profile (matdb.rs der App)
mod matdbwin;
// 3D-Modelle: STL/3MF/OBJ lesen, schneiden, erkennen (modelcore.rs, stlwin.rs) – Rechnungen der App unverändert
#[path = "../../src-tauri/src/stlslice.rs"]
#[allow(dead_code)]
mod stlslice;
#[path = "../../src-tauri/src/meshimport.rs"]
#[allow(dead_code)]
mod meshimport;
#[path = "../../src-wasm/stlshade.rs"]
#[allow(dead_code)]
mod stlshade;
mod modelcore;
mod stlwin;
/// STEP-Dateien: OpenCascade (public/occt, WebAssembly) ohne Web-Ansicht, Auftrag im Hintergrund
mod stepjob;
mod stepocct;
mod wasmeh;
#[path = "../../src-tauri/src/undercut.rs"]
#[allow(dead_code)]
mod undercut;
mod modelcam;
// 3D-Fräsen eines Modells: Drehachse (rotary3d.rs), Flächen anklicken (facepick.rs) – Rechnungen der App unverändert
#[path = "../../src-tauri/src/rotary3d.rs"]
#[allow(dead_code)]
mod rotary3d;
#[path = "../../src-tauri/src/facepick.rs"]
#[allow(dead_code)]
mod facepick;
mod modelrot;
mod modelview;
mod modelwin;
// STL für den 3D-Druck (stlexport.rs): Körper und Datei rechnen die Module der App
#[path = "../../src-tauri/src/body3d.rs"]
#[allow(dead_code)]
mod body3d;
#[path = "../../src-tauri/src/solid.rs"]
#[allow(dead_code)]
mod solid;
#[path = "../../src-wasm/shellout.rs"]
#[allow(dead_code)]
mod shellout;
mod stlexport;
#[path = "../../src-tauri/src/meshlayers.rs"]
#[allow(dead_code)]
mod meshlayers;
#[path = "../../src-tauri/src/meshweave.rs"]
mod meshweave;
// Faltnetz (Bastelbogen) aus einem 3D-Modell
#[path = "../../src-tauri/src/meshfold.rs"]
mod meshfold;
// Deko-Aufsteller (Silhouette mit Lasche im Sockel)
#[path = "../../src-tauri/src/standee.rs"]
mod standee;
// Lamellen-Wand (Wandverkleidung aus geformten Lamellen auf einer Rückwand)
#[path = "../../src-tauri/src/slatwall.rs"]
mod slatwall;
mod stllay;
// 3D-Modell reparieren und bearbeiten (meshedit.rs), kleiner 3D-Betrachter (meshview.rs) – Rechnung meshfix.rs der App
#[path = "../../src-tauri/src/meshfix.rs"]
#[allow(dead_code)]
mod meshfix;
mod meshview;
mod meshedit;
// 3D-Körper aus der Skizze (bodywin.rs), Befehle dieses Pakets (a6b.rs)
mod bodywin;
// zweiseitig fräsen: Einrichten, Rückseite, durchfräsen, prüfen (twowin.rs)
mod twowin;
// Fräsen und Lasern in einem Auftrag: Regeln und Bedienung
mod laserstep;
mod laserstepui;
mod a6b;
mod rpjob;
mod rpsect;

// Lange Platte: fertiges Fräsprogramm in Abschnitte mit Passstiften teilen (longwin.rs)
#[path = "../../src-tauri/src/longboard.rs"]
#[allow(dead_code)]
mod longboard;
// Großes Teil in Stücke teilen (seamcore.rs, seamwin.rs)
#[path = "../../src-tauri/src/seamsplit.rs"]
#[allow(dead_code)]
mod seamsplit;
#[path = "../../src-tauri/src/splitpieces.rs"]
#[allow(dead_code)]
mod splitpieces;
#[path = "../../src-tauri/src/splitbeam.rs"]
#[allow(dead_code)]
mod splitbeam;
#[path = "../../src-tauri/src/genrun.rs"]
#[allow(dead_code)]
mod genrun;
#[path = "../../src-tauri/src/genresult.rs"]
#[allow(dead_code)]
mod genresult;
#[path = "../../src-tauri/src/linkedcopies.rs"]
#[allow(dead_code)]
mod linkedcopies;
#[path = "../../src-tauri/src/plotter.rs"]
#[allow(dead_code)]
mod plotter;
#[path = "../../src-wasm/plotset.rs"]
#[allow(dead_code)]
mod plotset;
// Senden an einen Schneideplotter (USB-Drucker oder serieller Port) – unverändert aus der App
#[path = "../../src-tauri/src/plotsend.rs"]
#[allow(dead_code)]
mod plotsend;

// Reiter „Auftrag“: Kosten, eigene Zeilen, Einrichteblatt, Export (costwin.rs, glineswin.rs, sheetwin.rs, exportwin.rs)
#[path = "../../src-tauri/src/setupsheet.rs"]
#[allow(dead_code)]
mod setupsheet;
#[path = "../../src-tauri/src/sheetpage.rs"]
#[allow(dead_code)]
mod sheetpage;
#[path = "../../src-tauri/src/vexport.rs"]
#[allow(dead_code)]
mod vexport;
mod costwin;
mod exportwin;
mod glineswin;
mod jobwins;
mod sheetwin;
mod sheetscan;
mod scanwin;

mod curvetools;
// weiche Kurve zwischen zwei Linien
mod blendcurve;
// Bezugspunkt für Lage und Größe
mod refpoint;
mod drawlayers;
mod layerwin;
mod drawtools;
mod genpost;
mod imgcut;
mod insertproj;
mod edstore;
mod selgrip;
mod typedbox;
mod a2;
// Restliche Stücke der App (Testkarte ablesen, Platte nach dem Job …)
mod platejob;
mod rest;
mod tcardread;
mod conlog;
mod woff;
mod remember;
mod rackview;
mod langpack;
mod supporttip;
mod bugwin;
mod handbook;
mod openfile;
mod winhelp;
/// Seiten und Bilder des Handbuchs
mod hbpages;
mod hbpics;
mod surfwin;
mod samplewin;
#[path = "../../src-ui/bugrep.rs"]
mod bugrep;
mod wifiscan;
mod cmdline;
mod cmdsearch;
mod ctxmenu;
mod dupwin;
mod lighttheme;
mod headmark;
mod press;
mod linelook;
mod startpage;
mod toolview;
// Platine fräsen (pcbcore.rs, pcbwin.rs): Lesen, Platine, Isolationsbahnen – dieselben Rechnungen wie die App
#[path = "../../src-tauri/src/pcbparse.rs"]
#[allow(dead_code)]
mod pcbparse;
#[path = "../../src-tauri/src/pcbiso.rs"]
#[allow(dead_code)]
mod pcbiso;
#[path = "../../src-tauri/src/pcbjob.rs"]
#[allow(dead_code)]
mod pcbjob;
mod pcbcore;
mod pcbwin;
mod imgtools;
// Werkstatt-Geräte mit dem Job schalten (workshopwin.rs) – Rechnung und Senden der App
#[path = "../../src-tauri/src/camfetch.rs"]
#[allow(dead_code)]
mod camfetch;
#[path = "../../src-tauri/src/workshop.rs"]
#[allow(dead_code)]
mod workshop;
mod workshopwin;
mod a9;
mod a9b;
mod linked;
// mm/Zoll: Rechnen und Lesen getippter Längen wie die App (unitfld.rs)
#[path = "../../src-tauri/src/units.rs"]
#[allow(dead_code)]
mod units;
mod unitfld;
mod unittpl;
// Zeichnung neu einlesen (reimpwin.rs): Plan und Ausführen wie die App
#[path = "../../src-tauri/src/reimport.rs"]
#[allow(dead_code)]
mod reimport;
#[path = "../../src-tauri/src/reimportapply.rs"]
#[allow(dead_code)]
mod reimportapply;
mod reimpwin;

mod edit;
mod automode;
mod editcmd;
mod editcmd2;
mod editwin;
mod editwin2;
mod gcode;
mod gcodeimage;
mod gcodeother;
mod gcodesteps;
// Text-Werkzeug: Systemschriften (nur gefundene Dateien) und die Tabelle der mitgelieferten Schriften
#[path = "../../src-tauri/src/fonts.rs"]
#[allow(dead_code)]
mod fonts;
#[path = "../../src-wasm/fonttable.rs"]
#[allow(dead_code)]
mod fonttable;

mod fontlib;
// eigene Schriften: Aufbewahren wie die App, im Ordner des Probestücks (userfonts.rs)
#[path = "../../src-tauri/src/user_fonts.rs"]
#[allow(dead_code)]
mod user_fonts;
mod userfonts;
mod gearwin;
mod gens;
mod gpu;
mod icons;
mod import;
mod picture;
mod engwin;
mod extras;
// Extras → Grat, Profilleiste und Schriften
mod decowin;
mod fonttest;
// Extras → Knoten-Editor: Knoten-Tabelle, Regeln und Knoten aus der App
#[path = "../../src-wasm/nodedefs.rs"]
#[allow(dead_code)]
mod nodedefs;
#[path = "../../src-wasm/noderules.rs"]
#[allow(dead_code)]
mod noderules;
#[path = "../../src-tauri/src/nodegraph.rs"]
#[allow(dead_code)]
mod nodegraph;
mod ngcalc;
mod ngwin;
// Extras → Verbindungsstege: Stege und Zusammenschieben aus der App (joinstrips.rs braucht nest.rs)
#[path = "../../src-tauri/src/joinstrips.rs"]
#[allow(dead_code)]
mod joinstrips;
#[path = "../../src-tauri/src/nest.rs"]
#[allow(dead_code)]
mod nest;
#[path = "../../src-wasm/nestprep.rs"]
#[allow(dead_code)]
mod nestprep;
#[path = "../../src-tauri/src/bedmode.rs"]
#[allow(dead_code)]
mod bedmode;
mod nestwin;
#[path = "../../src-tauri/src/carvesim.rs"]
#[allow(dead_code)]
mod carvesim;
#[path = "../../src-tauri/src/deco.rs"]
#[allow(dead_code)]
mod deco;
mod texwin;
mod stripswin;
mod nameswin;
mod calcnum;
// Extras → Seriennummern: Platzhalter und CSV aus der App (serialtext.rs braucht js_trim aus wifiplan.rs)
#[path = "../../src-wasm/serialtext.rs"]
#[allow(dead_code)]
mod serialtext;
#[path = "../../src-wasm/wifiplan.rs"]
#[allow(dead_code)]
mod wifiplan;
mod serialwin;
mod pcwin;
mod facewin;
mod shapelibwin;
mod imgview;
mod imgwin;
mod colorwin;
mod mach;
mod machtab;
// Frequenzumrichter (Modbus RTU/TCP) im Reiter Maschine → Werkzeug: Verbindung und Register aus der App (vfd.rs, modbus.rs),
// Felder/Anzeige aus src-wasm/vfdui.rs (braucht rightpanel.rs für die Vorlage), Ablauf vfdlink.rs, Abschnitt vfdtab.rs
#[path = "../../src-tauri/src/modbus.rs"]
#[allow(dead_code)]
mod modbus;
#[path = "../../src-tauri/src/vfd.rs"]
#[allow(dead_code)]
mod vfd;
#[path = "../../src-wasm/rightpanel.rs"]
#[allow(dead_code)]
mod rightpanel;
#[path = "../../src-wasm/vfdui.rs"]
#[allow(dead_code)]
mod vfdui;
mod vfdlink;
mod vfdtab;
// Eingänge (Lämpchen), Endschalter testen, M119 (wie src-ui/pinh.rs)
mod pintab;
// Position & Job: Rahmen abfahren, Auftrag hier starten (wie src-ui/jobtoolw.rs)
mod chkrun;
mod jobcheck;
mod checkwin;
mod cmdgate;
mod connhelp;
mod demojob;
mod depthimg;
mod filedlg;
mod hidden;
mod jobstale;
mod jobtools;
mod splitask;
mod startgate;
mod steplimit;
mod stickout;
// Antasten, X/Y antasten, Koordinatensysteme, Kamera-Nullpunkt, Nullfahrt (probeio.rs, probetab.rs) – Rechnungen der App
#[path = "../../src-tauri/src/xyprobe.rs"]
mod xyprobe;
#[path = "../../src-tauri/src/cameraoffset.rs"]
#[allow(dead_code)]
mod cameraoffset;
// Kamera: Bild der IP-Kamera, Fadenkreuz, Ausrichten (camcore.rs Rechnung, camwin.rs Fenster) – Mathematik der App
#[path = "../../src-tauri/src/cameramath.rs"]
#[allow(dead_code)]
mod cameramath;
mod camcore;
mod camwin;
// Video aufnehmen (MJPEG-AVI in reinem Rust) und Material erkennen (materialdetect.rs der App)
mod camrec;
#[path = "../../src-tauri/src/materialdetect.rs"]
#[allow(dead_code)]
mod materialdetect;
mod matwin;
// USB-Kamera (nokhwa) und Kamerabild unter der Zeichnung
mod camunder;
mod usbcam;
#[path = "../../src-wasm/tcread.rs"]
#[allow(dead_code)]
mod tcread;
#[path = "../../src-wasm/camwin.rs"]
#[allow(dead_code)]
mod camcalc;
#[path = "../../src-ui/zerohome.rs"]
mod zerohome;
mod probeio;
mod probetab;
mod hmap;
// Werkzeugwechsel während eines Jobs (tcio.rs Ablauf, tctab.rs Fenster und Einstellungen)
mod tcio;
mod tcmag;
mod magwin;
mod boardinfo;
mod sphal;
#[path = "../../src-tauri/src/halinfo.rs"]
#[allow(dead_code)]
mod halinfo;
mod tctab;
// Paket B4: feste Spannplätze (places.rs der App, placeswin.rs)
#[path = "../../src-tauri/src/places.rs"]
#[allow(dead_code)]
mod places;
mod placeswin;
// Paket B4: Gamepad-Fahren (gamepad.rs + jogrules.rs der App, gpadio.rs Takt, gpadwin.rs Abschnitt)
#[path = "../../src-tauri/src/gamepad.rs"]
mod gamepad;
#[path = "../../src-tauri/src/jogrules.rs"]
#[allow(dead_code)]
mod jogrules;
mod gpadio;
mod gpadwin;
// Paket B4: überwachter Ordner (watchdir.rs der App, watchwin.rs) und Reiter Maschine → Extras
#[path = "../../src-tauri/src/watchdir.rs"]
#[allow(dead_code)]
mod watchdir;
mod watchwin;
// Paket B4: Job auf der SD-Karte des Boards (sdjob.rs der App, sdcard.rs)
#[path = "../../src-tauri/src/sdjob.rs"]
mod sdjob;
mod sdcard;
// Dateien auf der Karte: Protokoll (sdfiles.rs) und Fenster (sdwin.rs)
mod sdfiles;
mod sdwin;
#[path = "../../src-tauri/src/remote.rs"]
#[allow(dead_code)]
mod remote;
mod phonewin;
#[path = "../../src-wasm/toolnote.rs"]
#[allow(dead_code)]
mod toolnote;
#[cfg(test)]
mod fakegrbl;
// Paket B3: Makros, Spindel/Laser-Test, Tastatur-Fahren und Achsen A–C (macros.rs, macrotab.rs, spindle.rs, jogkeys.rs)
#[path = "../../src-ui/macrocalc.rs"]
mod macrocalc;
#[path = "../../src-wasm/laserfire.rs"]
#[allow(dead_code)]
mod laserfire;
mod macros;
mod macrotab;
mod spindle;
mod jogkeys;
mod ovpanel;
mod holdjog;
mod jobtab;
mod jobout;
mod lathewin;
mod plotwin;
mod libdata;
mod libpresets;
mod libpics;
mod libtab;
mod longwin;
mod measure;
mod contool;
mod nodeedit;
mod seamcore;
mod seamwin;
mod setuptab;
// Aussehen der Seiten Bibliothek/Einrichten wie die App (Karte, Knöpfe, Hinweise)
mod pagelook;
// Paket B6: Einstellungen ($$), Board flashen, WLAN (setpage.rs, flashpage.rs, wifipage.rs)
mod fncfgsimple;
mod fncfgui;
mod setpage;
// Seite „Board flashen“ (flashpw.rs/flashw.rs/flinsp.rs + Befehle flash_firmware/flash_zip aus lib.rs)
mod flashpage;
// Fenster „WLAN einrichten“ (wifih.rs + wifiplan.rs)
mod wifipage;
mod wiredraw;
mod natstore;
mod basecmd;
mod takeover;
mod bedtools;
mod projlib;
mod projsafe;
// Werkstatt-Sync (sync.rs/synch.rs/lsync.rs der App): Abgleich libsync.rs, Sicherung über store.rs
#[path = "../../src-tauri/src/store.rs"]
#[allow(dead_code)]
mod store;
#[path = "../../src-tauri/src/libsync.rs"]
#[allow(dead_code)]
mod libsync;
mod natsync;
mod project;
mod run;
mod runui;
mod resumeui;
mod wakejob;
mod stepcut;
mod guides;
mod evenspace;
mod textfill;
mod patterns;
mod livevars;
mod toolorder;
mod settings;
mod shell;
mod bedgrid;
// Rahmen des Hauptfensters wie die App: umbrechende Befehlsleiste, Breiten, Konsole, Statuszeile, Titel
mod chrome;
mod sim3d;
mod simextra;
mod simmatview;
mod simrig;
mod stockmesh;
// Maschine in der Material-Ansicht der Simulation (Bett, Pratzen, Portal, Laserkopf, Brenner)
#[path = "../../src-ui/machmesh.rs"]
#[allow(dead_code)]
mod machmesh;
// 3D-Netze mit Material auf der Grafikkarte (Tiefenpuffer, Maserung): mesh3d.rs, Rechnungen matlook.rs
mod matlook;
mod mattex;
mod cutfield;
mod cutedge;
mod flatmesh;
mod mesh3d;
mod stockplate;
mod rpstock;
// Paket A11b: weitere Bearbeitungen, Werkzeuge zuweisen, Inlay, Stege mit der Maus, Generatoren nochmal bearbeiten
mod a11b;
mod genedit;
mod inlay;
mod opspanel;
mod stockview;
mod tabtool;
#[path = "../../src-tauri/src/remnants.rs"]
#[allow(dead_code)]
mod remnants;
#[path = "../../src-tauri/src/simcarve.rs"]
#[allow(dead_code)]
mod simcarve;
#[path = "../../src-tauri/src/rotarysim.rs"]
#[allow(dead_code)]
mod rotarysim;
#[path = "../../src-wasm/carvetools.rs"]
#[allow(dead_code)]
mod carvetools;
mod matview;
#[path = "../../src-wasm/mattable.rs"]
#[allow(dead_code)]
mod mattable;
// 3D-Ansicht (view3dwin.rs): Körper, rundes Teil und Fräsergebnis wie die App
#[path = "../../src-wasm/partsmesh.rs"]
#[allow(dead_code)]
mod partsmesh;
#[path = "../../src-wasm/carvemesh.rs"]
#[allow(dead_code)]
mod carvemesh;
#[path = "../../src-wasm/carvescene.rs"]
#[allow(dead_code)]
mod carvescene;
mod view3dwin;
// Würfel zum Drehen der 3D-Ansichten
mod viewcube;
mod simtab;
// Simulation: G-Code bearbeiten (simw.rs/jobrun.rs der App) und G-Code nachschlagen (Liste aus src-wasm/gcoderef.rs)
mod simedit;
#[path = "../../src-wasm/gcoderef.rs"]
mod gcoderef;
mod grefwin;
mod connauto;
mod texts;
/// Updates ohne Tauri; die Kopie der AppImage ist derselbe Code wie in der App
mod updater;
mod updwin;
#[path = "../../src-tauri/src/updatefiles.rs"]
mod updatefiles;
mod textshape;
mod textwin;
#[cfg(target_os = "macos")]
mod memback;
mod mcp;
mod mcpbridge;
mod mcpdraw;
mod mcptools;
mod slots;
mod toolpic;
mod theme;
mod view2d;
mod design3d;

use eframe::egui::{self, RichText};
use eframe::egui_wgpu::{self, wgpu};
use project::{Project, Seg};
use std::path::PathBuf;
use texts::Texts;

/// Texte, die nur das Probestück braucht (in allen 7 Sprachdateien; geprüft in texts.rs)
pub const KEYS: &[&str] = &[
    "nat.yes",
    "nat.rp.libPage", "nat.open", "nat.saveAs", "nat.fit", "nat.gpu", "nat.gpuNow", "nat.gpuList", "nat.gpuAuto",
    "nat.gpuSaved", "nat.gpuMac", "nat.gpuRestart", "nat.type.discrete", "nat.type.integrated", "nat.type.virtual",
    "nat.type.cpu", "nat.type.other", "nat.status", "nat.frame", "nat.cursor", "nat.empty", "nat.boxes", "nat.opened",
    "nat.saved", "nat.saveAs", "nat.errOpen", "nat.errSave", "nat.lang", "nat.notYet", "nat.machUntested", "nat.pr.limits", "nat.camz.unsafe", "nat.camw.burnLoad", "nat.camw.burnLoaded", "nat.cam.denied",
    "nat.gc.refuse", "nat.gc.settings", "nat.gc.noSettings",
    "nat.gc.badSettings",
    "nat.run.reload", "nat.run.grblOnly", "nat.run.notIdle", "nat.run.held", "nat.sim.live", "nat.busy.settings", "nat.dlg.motion", "nat.disc.ask", "nat.slots.busy", "nat.slots.stopTip", "nat.slots.toolWait", "nat.slots.toolLog", "nat.slots.toolHeld", "nat.slots.toolGo", "nat.slots.selected", "nat.slots.removeTip", "nat.slots.mapOff",
    "nat.quit.title", "nat.quit.ask", "nat.quit.go", "nat.quit.stay", "nat.demo.badge", "nat.chk.btn", "nat.mag.sureFirst",
    "nat.lib.reset", "nat.lib.resetTip", "nat.lib.saveErr", 
    "nat.img.tooBig", "nat.img.broken",
    "nat.c3d.sim", "nat.c3d.simTip",
    "nat.exp.title", "nat.sheet.printTip", "nat.sheet.browserErr",
    "nat.prog.tab", "nat.prog.app", "nat.prog.machine", "nat.prog.hist", "nat.prog.grid", "nat.prog.gridStep", 
    "nat.step.wait", "nat.step.more", "nat.step.cancelled", "nat.step.time", "nat.step.broken",
    
];

/// Programm-Symbol. Ohne eigenes setzt eframe beim Start sein Standard-Symbol, auch über das des installierten Programms
fn program_icon(exe: &std::path::Path) -> egui::IconData {
    // installierte Mac-App: macOS nimmt das Symbol aus dem Paket (leer = eframe ändert nichts)
    if cfg!(target_os = "macos") && exe.to_string_lossy().contains(".app/Contents/MacOS/") {
        return egui::IconData::default();
    }
    eframe::icon_data::from_png_bytes(include_bytes!("../../src-tauri/icons/icon.png")).unwrap_or_default()
}

fn window_look(v: egui::ViewportBuilder) -> egui::ViewportBuilder {
    let v = v.with_icon(program_icon(&std::env::current_exe().unwrap_or_default()));
    // Linux: so findet der Schreibtisch den Menü-Eintrag zum Fenster (StartupWMClass im Paket) und damit das Symbol
    if cfg!(target_os = "linux") { v.with_app_id(updater::flatpak().unwrap_or_else(|| "cnc-craft".into())) } else { v }
}

#[cfg(target_os = "macos")]
#[global_allocator]
static MEMORY: memback::Memory = memback::Memory;

fn main() -> eframe::Result {
    // Brücke für Claude: kein Fenster, nur stdin/stdout (mcpbridge.rs)
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        mcpbridge::run();
        return Ok(());
    }
    let file = std::env::args_os().nth(1).map(|a| openfile::from_arg(&a));
    // Windows/Linux: läuft das Programm schon, öffnet es die Datei
    if openfile::hand_over(file.as_deref()) {
        return Ok(());
    }
    openfile::hook();
    let wanted = gpu::load_choice();
    let options = eframe::NativeOptions {
        viewport: window_look(egui::ViewportBuilder::default().with_title("CNC Craft").with_inner_size([1440.0, 900.0]).with_min_inner_size([980.0, 600.0])),
        // fester Ort: sonst hinge er am Fenster-Namen (app_id in window_look)
        persistence_path: eframe::storage_dir(gpu::APP_ID).map(|d| d.join("app.ron")),
        // Schablone für die Füllung der Laser-Ebenen (view2d.rs), passt zu gpu::STENCIL
        depth_buffer: 0,
        stencil_buffer: 8,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(egui_wgpu::WgpuSetupCreateNew {
                power_preference: wgpu::PowerPreference::HighPerformance,
                native_adapter_selector: Some(gpu::selector(wanted.clone())),
                ..egui_wgpu::WgpuSetupCreateNew::without_display_handle()
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(gpu::APP_ID, options, Box::new(move |cc| Ok(Box::new(App::new(cc, wanted, file)))))
}

struct Bench {
    left: u32,
    cpu: Vec<f32>,
    wall: Vec<f64>,
    last: Option<f64>,
}

struct App {
    tx: Texts,
    project: Project,
    path: Option<PathBuf>,
    view: view2d::View,
    boxes: usize,
    gear: gearwin::GearWin,
    gens: gens::GenWin,
    /// die ausgewählte Maschine; die anderen warten in `slots` (slots.rs)
    link: mach::Link,
    slots: slots::Slots,
    mui: machtab::MachUi,
    gpu_open: bool,
    /// Karte im Einsatz (Name, Art, Weg)
    gpu_now: Option<wgpu::AdapterInfo>,
    gpu_list: Vec<wgpu::AdapterInfo>,
    instance: Option<wgpu::Instance>,
    /// gespeicherte Wahl (gilt ab dem nächsten Start)
    gpu_choice: Option<String>,
    gpu_note: Option<String>,
    frame_ms: f32,
    seed: u64,
    bench: Option<Bench>,
    /// Zahnrad-Werte zum Speichern (nach „Aufs Bett“, wie die App)
    gear_saved: Option<String>,
    icons: icons::Icons,
    ed: edit::Editor,
    st: shell::UiState,
    sim: simtab::SimTab,
    /// Fenster der Bearbeiten-Befehle (editwin.rs)
    edw: editwin::EdWin,
    text: textwin::TextWin,
    /// geladener Job und ein Start, der gerade vorbereitet wird (run.rs)
    runner: run::Runner,
    /// Antasten, X/Y antasten, Nullpunkte (probetab.rs)
    probe: probetab::ProbeUi,
    /// Frequenzumrichter per Modbus (vfdtab.rs)
    vfd: vfdtab::VfdUi,
    /// Eingänge, Endschalter testen, M119 (pintab.rs)
    pins: pintab::PinUi,
    /// Rahmen abfahren, Auftrag hier starten (jobtools.rs)
    jt: jobtools::JobToolsUi,
    /// Fragen vor dem Start, Vorführung, Prüf-Lauf (startgate.rs)
    sg: startgate::StartUi,
    sd: sdwin::SdWin,
    /// Werkzeugwechsel (tctab.rs)
    tc: tctab::TcUi,
    /// Seite „Bibliothek“ (libtab.rs)
    lib: libtab::LibTab,
    sync: natsync::SyncState,
    /// Seite „Einrichten“ (setuptab.rs)
    setup: setuptab::SetupTab,
    /// Bilder: Fenster (imgwin.rs) und gerasterte Bilder für die Zeichenfläche (imgview.rs)
    iw: imgwin::ImgWin,
    imgs: imgview::ImgCache,
    /// Fenster aus dem Reiter „Auftrag“ (jobwins.rs)
    jw: jobwins::JobWins,
    /// Dreh-Fenster und Drehbank-Frage vor dem Start (lathewin.rs)
    lathe: lathewin::LatheWin,
    /// Plotter-Bereich, Vorschau und Senden (plotwin.rs)
    plot: plotwin::PlotWin,
    /// hält den Rechner wach, solange die Maschine arbeitet (wakejob.rs)
    wake: wakejob::Wake,
    /// Zeichen-Werkzeuge (drawtools.rs), Kurven (curvetools.rs), Bemaßung und Bedingungen (measure.rs)
    dt: drawtools::DrawState,
    cv: curvetools::CurveState,
    ms: measure::MeasureState,
    /// Lineal und Hilfslinien (guides.rs)
    gd: guides::State,
    /// Werkzeug „Bedingung“ (contool.rs)
    con: contool::ConState,
    /// Befehlssuche, Befehlszeile, Duplizieren, Rechtsklick, Startseite, Thema (a2.rs)
    a2: a2::A2,
    /// Fenster „Projekt einfügen“ (insertproj.rs)
    ins_ask: Option<insertproj::Ask>,
    /// Fenster der Extras-Tafel (extras.rs)
    ex: extras::ExWin,
    /// Fenster „Zeichen-Ebenen“
    lay: layerwin::LayerWin,
    /// Maschinen-Assistent, gemerkte Maschine, Seite „Programm“ (mwizwin.rs, progset.rs)
    mset: mwizwin::MachSet,
    /// Paket A9: Platine, Bild-Helfer, Plätze, Werkstatt … (a9.rs)
    a9: a9::A9,
    /// Paket A9b: verknüpfte Kopien, mm/Zoll, Neu-Importieren (a9b.rs)
    a9b: a9b::A9b,
    nest_win: Option<nestwin::NestWin>,
    /// Paket B3: Makros, Spindel/Laser-Test, Tastatur-Fahren (macrotab.rs, spindle.rs, jogkeys.rs)
    b3: macrotab::B3,
    /// feste Spannplätze (placeswin.rs)
    places: placeswin::PlacesUi,
    /// Gamepad-Fahren (gpadwin.rs / gpadio.rs)
    gp: gpadwin::GpadUi,
    /// überwachter Ordner (watchwin.rs)
    watch: watchwin::WatchUi,
    /// Handy-Ansicht (phonewin.rs), nach jedem Start aus
    phone: phonewin::PhoneUi,
    /// Paket B6: Seite „Einstellungen ($$)“ (setpage.rs)
    sp: setpage::SetPage,
    fl: flashpage::FlashPage,
    wf: wifipage::WifiPage,
    /// Updates (updater.rs)
    upd: updater::Upd,
    about: updwin::AboutUi,
    rest: rest::Rest,
    /// ungespeicherte Änderungen, automatische Sicherung (projsafe.rs); Bibliothek und Projekt (projlib.rs)
    safe: projsafe::Safe,
    mirror: projlib::Mirror,
    beds: bedtools::BedTools,
    /// Zugriff für Claude auf den Entwurf, ab Werk aus (mcp.rs)
    mcp: mcp::Mcp,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, wanted: Option<String>, file: Option<PathBuf>) -> Self {
        let get = |k: &str| cc.storage.and_then(|s| s.get_string(k));
        let lang = progset::start_lang().or_else(|| get("lang")).unwrap_or_else(texts::system_lang);
        let (mut gpu_now, mut instance) = (None, None);
        if let Some(rs) = &cc.wgpu_render_state {
            view2d::init(rs);
            sim3d::init(rs);
            mesh3d::init(rs);
            gpu_now = Some(rs.adapter.get_info());
            instance = Some(rs.instance.clone());
        }
        theme::apply(&cc.egui_ctx);
        // früher gemerkte Fensterplätze: nicht mehr verwenden (persist_egui_memory)
        cc.egui_ctx.memory_mut(|m| {
            m.reset_areas();
            m.data.clear();
        });
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
        let mut app = App {
            tx: Texts::new(&lang),
            project: Project::empty(),
            path: None,
            view: view2d::View::new(),
            boxes: 0,
            gear: gearwin::GearWin::new(get(gearwin::STORE_KEY)),
            gens: gens::GenWin::new(get),
            link: mach::Link::default(),
            slots: slots::Slots::default(),
            mui: machtab::MachUi::load(get(machtab::STORE_KEY)),
            gpu_open: false,
            gpu_now,
            gpu_list: Vec::new(),
            instance,
            gpu_choice: wanted,
            gpu_note: None,
            frame_ms: 0.0,
            seed,
            bench: None,
            gear_saved: None,
            icons: icons::Icons::default(),
            ed: edit::Editor::new(seed.rotate_left(17)),
            st: shell::UiState::new(),
            sim: simtab::SimTab::load(get(simtab::STORE_KEY)),
            edw: editwin::EdWin::new(),
            text: textwin::TextWin::default(),
            runner: run::Runner::default(),
            probe: probetab::ProbeUi::default(),
            vfd: vfdtab::VfdUi::default(),
            pins: pintab::PinUi::default(),
            jt: jobtools::JobToolsUi::default(),
            sg: startgate::StartUi::default(),
            sd: sdwin::SdWin::default(),
            tc: tctab::TcUi::default(),
            lib: libtab::LibTab::default(),
            sync: natsync::SyncState::default(),
            setup: setuptab::SetupTab::default(),
            iw: imgwin::ImgWin::default(),
            imgs: imgview::ImgCache::default(),
            jw: jobwins::JobWins::default(),
            lathe: lathewin::LatheWin::default(),
            plot: plotwin::PlotWin::default(),
            wake: Default::default(),
            dt: drawtools::DrawState::default(),
            cv: curvetools::CurveState::default(),
            ms: measure::MeasureState::default(),
            gd: guides::State::default(),
            con: contool::ConState::default(),
            a2: a2::A2::new(),
            ins_ask: None,
            ex: extras::ExWin::default(),
            lay: layerwin::LayerWin::default(),
            mset: mwizwin::MachSet::default(),
            a9: a9::A9::default(),
            a9b: a9b::A9b::new(),
            nest_win: None,
            b3: Default::default(),
            places: placeswin::PlacesUi::default(),
            gp: gpadwin::GpadUi::default(),
            watch: watchwin::WatchUi::default(),
            phone: phonewin::PhoneUi::default(),
            sp: Default::default(),
            fl: Default::default(),
            wf: Default::default(),
            upd: Default::default(),
            about: Default::default(),
            rest: Default::default(),
            safe: Default::default(),
            mirror: Default::default(),
            beds: Default::default(),
            mcp: Default::default(),
        };
        app.take_over(get(gens::oldapp::MARK).is_some());
        app.dt_init();
        app.chrome_load();
        app.prog_load();
        app.mw_restore();
        if let Some(n) = std::env::var("CNC_NATIVE_BENCH").ok().and_then(|v| v.parse::<usize>().ok()) {
            app.bench_fill(n);
        } else if let Some(f) = App::file_at_start(&cc.egui_ctx, file) {
            if App::sim_is_gcode(&f) {
                // G-Code-Datei beim Start: gleich in die Simulation (nur ansehen)
                app.sim_open_path(f);
                app.st.page = shell::Page::Sim;
            } else {
                app.open_path(f);
            }
        } else {
            app.refresh(true);
        }
        app.look_scene(&cc.egui_ctx);
        app.look_show();
        app.mcp_start(&cc.egui_ctx);
        app
    }

    /// Zeichnung neu an die Grafikkarte
    fn refresh(&mut self, fit: bool) {
        // Farbe je Maschinen-Art: Laser-Ebene, Drehbank oder Fräs-Art (linelook.rs)
        let look = self.line_look();
        let (segs, boxes) = self.project.segments(&look);
        self.boxes = boxes;
        // Materialansicht (matview.rs): Linien mit Breite, Füllungen; Sperrzonen wie alle Formen im Material-Aussehen
        if let Some(b) = self.mat_build() {
            self.view.set_wide(&b.segs, &b.widths, self.project.bed, fit);
            self.view.mat_fills = b.fills;
            self.view.set_fills(Default::default());
            self.view.zones = Vec::new();
            return;
        }
        self.view.mat_fills.clear();
        self.view.set(&segs, self.project.bed, fit);
        self.view.set_fills(look.fills(self.project.shapes()));
        self.view.zones = project::keep_zones(self.project.shapes());
    }

    /// Import: Dateien wählen (alle Formate, die das Probestück kann) und einlesen
    fn import_dialog(&mut self) {
        let vector = import::dialog_exts(&import::VECTOR);
        let gcode = import::dialog_exts(&import::GCODE);
        let image = import::dialog_exts(&import::IMAGE);
        let model = import::dialog_exts(&modelcore::EXTS);
        let all: Vec<String> = vector.iter().chain(&image).chain(&model).chain(&gcode).cloned().chain(import::dialog_exts(&["cncc"])).collect();
        fn list(v: &[String]) -> Vec<&str> {
            v.iter().map(String::as_str).collect()
        }
        let files = crate::filedlg::FileDialog::new()
            .set_title(self.tx.t("imp.dlgTitle"))
            .add_filter(self.tx.t("imp.fAll"), &list(&all))
            .add_filter(self.tx.t("imp.fVector"), &list(&vector))
            .add_filter(self.tx.t("imp.fImage"), &list(&image))
            .add_filter(self.tx.t("stl.dlgFilter"), &list(&model))
            .add_filter(self.tx.t("rp.gcode"), &list(&gcode))
            .add_filter(self.tx.t("imp.fProject"), &["cncc", "CNCC"])
            .pick_files();
        for p in files.unwrap_or_default() {
            self.import_path(p);
        }
    }

    /// Eine Datei einlesen (Dialog oder Ziehen ins Fenster): .cncc öffnet das Projekt, sonst werden Formen eingefügt
    fn import_path(&mut self, p: PathBuf) {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if import::ext_of(&name) == "cncc" {
            // liegt schon etwas auf den Betten: einfügen oder öffnen? (insertproj.rs)
            if self.project.beds.iter().all(Vec::is_empty) {
                self.open_path(p);
            } else {
                self.insert_path(p, true);
            }
            return;
        }
        let err = |me: &mut App, e: String| {
            let m = format!("{} {name}: {e}", me.tx.t("imp.error"));
            me.log(m);
        };
        let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        if size > import::MAX_FILE {
            return err(self, self.tx.t("svg.errTooBig"));
        }
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => return err(self, e.to_string()),
        };
        // dieselbe Zeichnung ist schon im Projekt: neu einlesen oder noch einmal einfügen? (reimpwin.rs)
        if self.reimport_ask(&name, &bytes) {
            return;
        }
        self.import_bytes(name, bytes);
    }

    /// Inhalt einer Datei einfügen (nach der Frage „schon im Projekt“)
    pub(crate) fn import_bytes(&mut self, name: String, bytes: Vec<u8>) {
        let err = |me: &mut App, e: String| {
            let m = format!("{} {name}: {e}", me.tx.t("imp.error"));
            me.log(m);
        };
        // Platinen-Dateien (Gerber, Bohrdatei, ZIP) ins Platinen-Fenster (pcbwin.rs)
        if self.pcb_import(&name, &bytes) {
            return;
        }
        // Bilder: erst fragen, was damit geschehen soll (gravieren oder nachzeichnen)
        if import::is_image(&name) {
            return self.import_image(name, bytes);
        }
        // 3D-Modelle: Fenster „3D-Modell in 2D umwandeln“ (stlwin.rs)
        if modelcore::is_model(&name) {
            return self.import_model(name, bytes);
        }
        match import::import(&self.tx, &name, &bytes, self.project.bed, &mut self.seed) {
            Ok(out) => {
                if !out.shapes.is_empty() {
                    self.ed.add(&mut self.project, out.shapes);
                    self.refresh(false);
                }
                for l in out.lines {
                    self.log(l);
                }
            }
            Err(e) => err(self, e),
        }
    }

    /// Messmodus: n Linienstücke als Zickzack-Linien über das Bett
    fn bench_fill(&mut self, n: usize) {
        let bed = [1000.0f64, 1000.0];
        self.project = Project::empty();
        self.project.bed = bed;
        let mut segs = Vec::with_capacity(n);
        let mut s = self.seed;
        let mut rnd = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % 1_000_000) as f32 / 1_000_000.0
        };
        let (w, h) = ((bed[0] * 2.0) as f32, (bed[1] * 2.0) as f32);
        let mut p = [rnd() * w, rnd() * h];
        for i in 0..n {
            if i % 200 == 0 {
                p = [rnd() * w, rnd() * h];
            }
            let q = [(p[0] + (rnd() - 0.5) * 12.0).clamp(0.0, w), (p[1] + (rnd() - 0.5) * 12.0).clamp(0.0, h)];
            segs.push(Seg { a: p, b: q, rgba: project::mode_color(["outside", "inside", "pocket", "on-line"][i / 200 % 4]) });
            p = q;
        }
        self.view.set(&segs, bed, true);
        self.bench = Some(Bench { left: 300, cpu: Vec::new(), wall: Vec::new(), last: None });
    }

    fn gpu_window(&mut self, ctx: &egui::Context) {
        if !self.gpu_open {
            return;
        }
        let mut open = true;
        let tx = &self.tx;
        let mut choice = self.gpu_choice.clone();
        let shapes = self.project.shapes().len();
        let segs = self.view.segments();
        let (frame_ms, boxes) = (self.frame_ms, self.boxes);
        crate::theme::window(format!("CNC Craft – {}", tx.t("nat.gpu"))).open(&mut open).collapsible(false).resizable(false).default_width(520.0).show(ctx, |ui| {
            ui.label(format!("{}  ·  {}", tx.tv("nat.status", &[("n", shapes.to_string()), ("segs", segs.to_string())]), tx.tv("nat.frame", &[("ms", format!("{frame_ms:.2}"))])));
            if boxes > 0 {
                ui.label(RichText::new(tx.tv("nat.boxes", &[("n", boxes.to_string())])).color(theme::MUTED));
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tx.t("nat.gpu")).font(theme::font(11.0, theme::W::Bold)));
            if let Some(g) = &self.gpu_now {
                ui.label(tx.tv("nat.gpuNow", &[("name", g.name.clone()), ("type", tx.t(gpu::kind_key(g.device_type))), ("backend", g.backend.to_string())]));
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tx.t("nat.gpuList")).font(theme::font(10.2, theme::W::Semi)));
            ui.radio_value(&mut choice, None, tx.t("nat.gpuAuto"));
            let mut seen = std::collections::BTreeSet::new();
            for a in &self.gpu_list {
                if !seen.insert(a.name.clone()) {
                    continue;
                }
                let text = format!("{} – {} ({})", a.name, tx.t(gpu::kind_key(a.device_type)), a.backend);
                ui.radio_value(&mut choice, Some(a.name.clone()), text);
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tx.t("nat.gpuRestart")).color(theme::MUTED));
            ui.label(RichText::new(tx.t("nat.gpuMac")).color(theme::MUTED));
            if let Some(n) = &self.gpu_note {
                ui.label(RichText::new(n).color(theme::SUCCESS));
            }
        });
        if choice != self.gpu_choice {
            self.gpu_choice = choice;
            self.gpu_note = Some(match gpu::save_choice(self.gpu_choice.as_deref()) {
                Ok(()) => self.tx.t("nat.gpuSaved"),
                Err(e) => self.tx.tv("nat.errSave", &[("e", e)]),
            });
        }
        if !open {
            self.gpu_open = false;
            self.gpu_note = None;
        }
    }

    fn bench_step(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(b) = self.bench.as_mut() else { return };
        let now = ctx.input(|i| i.time);
        if let Some(l) = b.last {
            b.wall.push((now - l) * 1000.0);
        }
        b.last = Some(now);
        if let Some(c) = frame.info().cpu_usage {
            b.cpu.push(c * 1000.0);
        }
        // jedes Bild ein wenig verschieben, damit wirklich neu gezeichnet wird
        self.view.off.x += if b.left % 2 == 0 { 3.0 } else { -3.0 };
        b.left = b.left.saturating_sub(1);
        if b.left == 0 {
            let med = |v: &mut Vec<f64>| {
                v.sort_by(|a, b| a.total_cmp(b));
                v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
            };
            let mut cpu: Vec<f64> = b.cpu.iter().skip(20).map(|&v| v as f64).collect();
            let mut wall: Vec<f64> = b.wall.iter().skip(20).copied().collect();
            println!(
                "bench: {} segments, gpu {:?}, cpu per frame median {:.2} ms, time between frames median {:.2} ms",
                self.view.segments(),
                self.gpu_now.as_ref().map(|g| g.name.clone()),
                med(&mut cpu),
                med(&mut wall)
            );
            self.bench = None;
            if std::env::var("CNC_NATIVE_BENCH_EXIT").is_ok() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else {
            ctx.request_repaint();
        }
    }
}

impl eframe::App for App {
    /// Bilder machen (pagelook.rs): Maus und Tasten zählen nicht, sonst verschiebt eine zufällige Bewegung das Bild
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if crate::pagelook::shot_path().is_some() {
            input.events.clear();
        }
    }

    /// läuft auch, wenn das Fenster verdeckt oder klein gemacht ist – dann ruht `ui` (hidden.rs)
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Schließen, solange eine Maschine arbeitet: erst fragen (slots.rs)
        self.quit_check(ctx);
        if ctx.input(|i| i.viewport().visible()) == Some(false) {
            self.hidden_poll(ctx);
        }
        self.mcp_poll(ctx);
        self.files_poll(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        theme::set_middle(&ctx);
        calcnum::tab_selects(&ctx);
        viewcube::set_labels(&ctx, &self.tx);
        self.lib_sync();
        self.safe_frame(&ctx);
        self.machine_poll(&ctx);
        self.awake_frame();
        self.probe_poll(&ctx);
        self.tc_poll(&ctx);
        self.spindle_poll(&ctx);
        self.ov_poll(&ctx);
        self.sg_tick(&ctx);
        self.sg_frame(&ctx);
        self.board_info_poll();
        self.keyjog_poll(&ctx);
        self.holdjog_poll(&ctx);
        self.macro_poll(&ctx);
        self.sp_poll(&ctx);
        self.fl_poll(&ctx);
        self.wf_poll(&ctx);
        self.wifi_window(&ctx);
        self.upd_poll(&ctx);
        self.sync_poll(&ctx);
        self.sync_window(&ctx);
        if let Some(c) = frame.info().cpu_usage {
            self.frame_ms = self.frame_ms * 0.8 + c * 1000.0 * 0.2;
        }
        // Datei ins Fenster gezogen
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for p in dropped {
            // auf der Simulations-Seite: G-Code dorthin (nur anzeigen), alles andere wie immer in die Zeichnung
            if self.st.page == shell::Page::Sim && App::sim_is_gcode(&p) {
                self.sim_open_path(p);
            } else {
                self.import_path(p);
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.shell(ui));
        self.slots_frame(&ctx);
        let mode = self.project.bed_mode(self.project.active).to_string();
        let gctx = gearwin::Ctx { mill: !matches!(mode.as_str(), "laser" | "plasma" | "plotter"), tool: None, mode: mode.clone() };
        if let Some(p) = self.gear.ui(&ctx, &self.tx, &gctx) {
            let names = gearwin::labels(&self.tx, &p.o, &p.r);
            let layer = self.project.cut_layer();
            let shapes = match &p.stamped {
                // mit Symbolen: wie die anderen Generatoren (gleiche Reihe, Symbole auf ihre Ebenen)
                Some(out) => {
                    let mut out = out.clone();
                    for (part, name) in out.parts.iter_mut().zip(&names) {
                        part.label = name.clone();
                    }
                    let l = layer.as_deref();
                    self.gens.set_layers(&self.project);
                    let (mut s, _) = gens::place_all_by(&out, &[], self.project.bed, gens::Lay { cut: l, mark: l, eng: l }, None, &|_| "gear", &mut self.seed);
                    self.gens.stamp_layers(&mut s);
                    s
                }
                None => gearwin::place(&p.r, self.project.bed, &names, layer.as_deref(), &mut self.seed),
            };
            let k = p.r["parts"].as_array().map_or(0, |a| a.len());
            self.ed.add(&mut self.project, shapes);
            self.refresh(false);
            let what = self.tx.t(&format!("gear.kind.{}", p.o.kind));
            let m = self.tx.tv("gear.placed", &[("n", k.to_string()), ("what", what)]);
            self.log(m);
            self.gear_saved = Some(p.saved);
        }
        let gc = gens::Ctx { tx: &self.tx, bed: self.project.bed, mode: &mode, tool_d: None };
        let layer = self.project.cut_layer();
        self.gens.set_no_z(gens::test_card::no_z(self.link.connected(), self.link.settings.get("$132").map(String::as_str)));
        self.gens.set_layers(&self.project);
        if let Some(p) = self.gens.ui(&ctx, &gc, layer.as_deref(), &mut self.seed) {
            for (src, s) in p.sources {
                self.imgs.prime(&src, s);
            }
            // eigenes Einfügen (Testkarte): Ebenen anlegen, Formen mit ihren Werten
            let shapes = match &p.own {
                Some(op) => gens::place_own(op, &mut self.project, &mut self.seed),
                None => p.shapes,
            };
            // QR-Code mit `qrData`, Falz-Ebene der Faltschachtel, Maske unter dem Puzzle (genpost.rs)
            if p.kind == "qrCode" {
                self.qr_placed(&p.settings, p.edit, p.done);
            } else {
                let shapes = genpost::finish(shapes, p.kind, &p.settings, &mode, &mut self.project, &self.tx, &mut self.seed);
                self.gen_placed(shapes, p.kind, &p.settings, p.edit, p.done, p.over.as_ref());
            }
        }
        self.edit_windows(&ctx);
        self.text_ui(&ctx);
        self.image_windows(&ctx);
        self.model_windows(&ctx);
        self.job_windows(&ctx);
        self.extras_windows(&ctx);
        self.layers_frame(&ctx);
        self.a9_windows(&ctx);
        self.a9b_windows(&ctx);
        self.a11b_windows(&ctx);
        self.rest_windows(&ctx);
        self.places_windows(&ctx);
        self.matdb_window(&ctx);
        self.gpad_frame(&ctx);
        self.card_frame(&ctx);
        self.phone_frame();
        self.gpu_window(&ctx);
        self.mw_window(&ctx);
        // Start in Vorbereitung: Antwort auf $$ abwarten, Checkliste zeigen (run.rs, runui.rs)
        self.run_frame(&ctx);
        self.resume_frame(&ctx);
        self.bed_frame(&ctx);
        self.safe_windows(&ctx);
        // zuletzt: helles Thema färbt alles Gemalte um (a2.rs, lighttheme.rs)
        self.a2_windows(&ctx);
        self.bench_step(&ctx, frame);
        self.look_shot(&ctx);
    }

    /// Lage der Fenster nicht über den Neustart merken: sie gehen wie in der App in der Mitte auf
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("lang", self.tx.lang.clone());
        if let Some(g) = &self.gear_saved {
            storage.set_string(gearwin::STORE_KEY, g.clone());
        }
        for (k, v) in &self.gens.stored {
            storage.set_string(k, v.clone());
        }
        storage.set_string(machtab::STORE_KEY, self.mui.to_json());
        storage.set_string(simtab::STORE_KEY, self.sim.prefs_json());
    }

    /// Programm wird geschlossen: läuft ein Job, erst anhalten (Vorschub-Halt, Reset), dann trennen – wie close_all in lib.rs
    fn on_exit(&mut self) {
        // ein laufendes Senden an den Plotter anhalten (danach `PU;`), wie beim Schließen der App
        plotsend::stop_and_wait(std::time::Duration::from_secs(3));
        // USB-Kamera anhalten (Faden hält den Strom selbst an)
        self.probe.camv.feed.stop_usb();
        self.close_all_blocking();
        // Spindel am Umrichter (Modbus) ebenfalls anhalten, wie vfd::stop_blocking der App
        self.vfd_on_exit();
        // erst wenn die Maschine steht: nicht gespeicherte Änderungen sichern
        self.safe_on_exit();
        // ganz zuletzt: neue Version starten (updater.rs) – erst wenn alle Maschinen angehalten sind
        if let Some(a) = self.upd.at_exit.take() {
            updater::finish(&a);
        }
    }
}

#[cfg(test)]
mod icon_tests {
    /// nie das Standard-Symbol von eframe: direkt gestartet unser Bild, in der installierten Mac-App das aus dem Paket
    #[test]
    fn program_icon_is_ours() {
        let i = super::program_icon(std::path::Path::new("/x/target/release/cnc-craft-native"));
        assert_eq!((i.width, i.height, i.rgba.len()), (512, 512, 512 * 512 * 4));
        let app = super::program_icon(std::path::Path::new("/Applications/CNC Craft.app/Contents/MacOS/cnc-craft"));
        assert_eq!(app.width == 0, cfg!(target_os = "macos"));
    }
}
