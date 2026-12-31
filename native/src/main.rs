//! CNC CRAFT – das Programm (seit 0.6.0): ganz in Rust, Fenster und Bedienung mit egui, gezeichnet über wgpu (Metal, DirectX 12,
//! Vulkan) auf der stärksten oder einer gewählten Grafikkarte.
//! - Hauptfenster: shell.rs, Farben/Schrift/Symbole aus theme.rs und icons.rs; 2D-Ansicht: view2d.rs, bearbeiten: edit.rs
//! - G-Code: gcode.rs und jobtab.rs, Maschine: mach.rs
//! - Rechnungen ohne Oberfläche (Geometrie, G-Code, Einlesen, Maschinen-Verbindung) liegen in core/src und sind hier mit #[path]
//!   eingebunden, die Texte in src/i18n/lang.
//! Kommentare wie „wie in der App“, „laserCam.ts“ oder „src-ui/…“ meinen das alte Programm bis 0.5.2 (Tauri, TypeScript). Es steht nicht
//! mehr im Projekt; anschauen: Git-Markierung `before-tauri-cleanup`.
//!
//! Start: `npm run native` (oder `cd native && cargo run --release -- [Datei.cncc]`).
//! Messen: `CNC_NATIVE_BENCH=400000 cargo run --release` legt 400 000 Linienstücke an, verschiebt die Ansicht 300 Bilder lang
//! und schreibt die Zeiten in die Konsole.
// Windows: kein schwarzes Konsolen-Fenster hinter dem Programm (im Entwicklungs-Build bleibt es für Meldungen)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// boards.rs (Anschlusspläne) baut große json!-Werte – wie in src-ui/lib.rs
#![recursion_limit = "512"]

// Rechner und Bildschirm wach halten, solange ein Job läuft (wakejob.rs)
#[path = "../../core/src/awake.rs"]
mod awake;
// Flächen in Dreiecke (Sperrzonen in view2d.rs, Shield-Umriss in wiredraw.rs)
#[path = "../../core/src/earcut.rs"]
#[allow(dead_code)]
mod earcut;
#[path = "../../core/src/gcodesim.rs"]
#[allow(dead_code)]
mod gcodesim;
#[path = "../../core/src/gcodeshapes.rs"]
mod gcodeshapes;
#[path = "../../core/src/jsmath.rs"]
#[allow(dead_code)]
mod jsmath;
#[path = "../../core/src/shapes.rs"]
#[allow(dead_code)]
mod shapes;
#[path = "../../core/src/polyclip.rs"]
#[allow(dead_code)]
mod polyclip;
// Maschine (GRBL-Familie): Verbindung, Job, Stopp wie in der App
#[path = "../../core/src/machine.rs"]
#[allow(dead_code)]
mod machine;
#[path = "../../core/src/grbl.rs"]
#[allow(dead_code)]
mod grbl;
#[path = "../../core/src/checkmode.rs"]
#[allow(dead_code)]
mod checkmode;
#[path = "../../core/src/serial.rs"]
#[allow(dead_code)]
mod serial;
#[path = "../../core/src/marlin.rs"]
#[allow(dead_code)]
mod marlin;
#[path = "../../core/src/ruida.rs"]
#[allow(dead_code)]
mod ruida;
// Marlin, Ruida, K40, 📡-Suche und USB-Suche: Verbindungen und Suchen unverändert aus der App (protos.rs, connfind.rs)
#[path = "../../core/src/k40.rs"]
#[allow(dead_code)]
mod k40;
#[path = "../../core/src/usb_k40.rs"]
#[allow(dead_code)]
mod usb_k40;
#[path = "../../core/src/controller.rs"]
#[allow(dead_code)]
mod controller;
#[path = "../../core/src/netscan.rs"]
#[allow(dead_code)]
mod netscan;
#[path = "../../core/src/portscan.rs"]
#[allow(dead_code)]
mod portscan;
mod protos;
mod connfind;
#[cfg(test)]
mod fakeproto;
#[path = "../../core/src/esppart.rs"]
mod esppart;
#[path = "../../core/src/flash.rs"]
#[allow(dead_code)]
mod flash;
#[path = "../../core/src/elfimg.rs"]
#[allow(dead_code)]
mod elfimg;
#[path = "../../core/src/fwzip.rs"]
#[allow(dead_code)]
mod fwzip;
#[path = "../../core/src/holepat.rs"]
mod holepat;
#[path = "../../core/src/generators.rs"]
#[allow(dead_code)]
mod generators;
#[path = "../../core/src/geargen.rs"]
#[allow(dead_code)]
mod geargen;
#[path = "../../core/src/ringgear.rs"]
mod ringgear;
#[path = "../../core/src/polyoffset.rs"]
#[allow(dead_code)]
mod polyoffset;
#[path = "../../core/src/boxgen.rs"]
#[allow(dead_code)]
mod boxgen;
#[path = "../../core/src/boxflat.rs"]
mod boxflat;
#[path = "../../core/src/boxpattern.rs"]
#[allow(dead_code)]
mod boxpattern;
#[path = "../../core/src/joints.rs"]
#[allow(dead_code)]
mod joints;
#[path = "../../core/src/nameconnect.rs"]
#[allow(dead_code)]
mod nameconnect;
#[path = "../../core/src/seasonshapes.rs"]
#[allow(dead_code)]
mod seasonshapes;
#[path = "../../core/src/landscape.rs"]
#[allow(dead_code)]
mod landscape;
// Werkstatt & Technik (Scharnier, Verbindung, Maßstab, QR, Puzzle, eigene Teile): Rechnungen aus der App
#[path = "../../core/src/puzzle.rs"]
#[allow(dead_code)]
mod puzzle;
#[path = "../../core/src/qrencode.rs"]
#[allow(dead_code)]
mod qrencode;
#[path = "../../core/src/datamatrix.rs"]
mod datamatrix;
#[path = "../../core/src/barcode.rs"]
#[allow(dead_code)]
mod barcode;
#[path = "../../core/src/parttpl.rs"]
#[allow(dead_code)]
mod parttpl;
#[path = "../../core/src/calc.rs"]
#[allow(dead_code)]
mod calc;
#[path = "../../core/src/singleline.rs"]
#[allow(dead_code)]
mod singleline;
#[path = "../../core/src/gcodelint.rs"]
#[allow(dead_code)]
mod gcodelint;
#[path = "../../core/src/textwrap.rs"]
#[allow(dead_code)]
mod textwrap;
#[path = "../../core/src/importdxf.rs"]
#[allow(dead_code)]
mod importdxf;
#[path = "../../core/src/importsvg.rs"]
#[allow(dead_code)]
mod importsvg;
#[path = "../../core/src/importplt.rs"]
#[allow(dead_code)]
mod importplt;
#[path = "../../core/src/ornament.rs"]
#[allow(dead_code)]
mod ornament;
#[path = "../../core/src/shapebox.rs"]
#[allow(dead_code)]
mod shapebox;
#[path = "../../core/src/foldbox.rs"]
#[allow(dead_code)]
mod foldbox;
#[path = "../../core/src/birdhouse.rs"]
#[allow(dead_code)]
mod birdhouse;
#[path = "../../core/src/candyholder.rs"]
#[allow(dead_code)]
mod candyholder;
// Text-Generatoren (Buchstaben-Stecker, Wortplättchen, Geburtsbuchstabe): Rechnungen aus der App
#[path = "../../core/src/lettertopper.rs"]
#[allow(dead_code)]
mod lettertopper;
#[path = "../../core/src/wordtiles.rs"]
#[allow(dead_code)]
mod wordtiles;
#[path = "../../core/src/birthletter.rs"]
#[allow(dead_code)]
mod birthletter;
// Namen-Generator: Symbole aus der Formen-Bibliothek und die eigenen Namen-Symbole der App
#[path = "../../core/src/shapelib.rs"]
#[allow(dead_code)]
mod shapelib;
#[path = "../../core/src/nameicons.rs"]
#[allow(dead_code)]
mod nameicons;
#[path = "../../core/src/slotparts.rs"]
#[allow(dead_code)]
mod slotparts;
#[path = "../../core/src/diagdivider.rs"]
mod diagdivider;
// Deko (Schattenbox, Familien-Schmuck, Testkarte): Rechnungen aus der App
#[path = "../../core/src/shadowbox.rs"]
#[allow(dead_code)]
mod shadowbox;
// Schicht-Anhänger: Rechnung in core/src
#[path = "../../core/src/layerorn.rs"]
mod layerorn;
#[path = "../../core/src/layerscene.rs"]
mod layerscene;
mod lookscene;
#[path = "../../core/src/centreline.rs"]
mod centreline;
mod centrecmd;
#[path = "../../core/src/familydeco.rs"]
#[allow(dead_code)]
mod familydeco;
#[path = "../../core/src/testcard.rs"]
#[allow(dead_code)]
mod testcard;
#[path = "../../core/src/themes.rs"]
#[allow(dead_code)]
mod themes;
#[path = "../../core/src/smallparts.rs"]
#[allow(dead_code)]
mod smallparts;
#[path = "../../core/src/icons.rs"]
#[allow(dead_code)]
mod appicons;
#[path = "../../core/src/emojimap.rs"]
#[allow(dead_code)]
mod emojimap;
// Texte mit den Symbolen der App statt Emojis
mod emotext;
#[path = "../../core/src/histkind.rs"]
#[allow(dead_code)]
mod histkind;
// Einlesen von Dateien (Import): dieselben Leser wie die App
#[path = "../../core/src/importclip.rs"]
mod importclip;
#[path = "../../core/src/importeps.rs"]
mod importeps;
#[path = "../../core/src/importpdf.rs"]
#[allow(dead_code)]
mod importpdf;
#[path = "../../core/src/lbrn.rs"]
mod lbrn;
#[path = "../../core/src/svgdoc.rs"]
#[allow(dead_code)]
mod svgdoc;
#[path = "../../core/src/importjoin.rs"]
#[allow(dead_code)]
mod importjoin;
// Teile erkennen (jedes Teil eine Gruppe) wie nach dem Import in der App
#[path = "../../core/src/trim.rs"]
#[allow(dead_code)]
mod trim;
#[path = "../../core/src/jobtext.rs"]
#[allow(dead_code)]
mod jobtext;
#[path = "../../core/src/editmath.rs"]
#[allow(dead_code)]
mod editmath;
// Zeichen-Werkzeuge: Fang (Schnitt, Lot, Tangente), Ecke/Verlängern, Bedingungen lösen
#[path = "../../core/src/snapgeom.rs"]
#[allow(dead_code)]
mod snapgeom;
#[path = "../../core/src/sketchsolve.rs"]
#[allow(dead_code)]
mod sketchsolve;
// G-Code (Auftrag-Reiter, gcode.rs): dieselben Rechnungen wie die App – Auftrag bauen, G-Code, Schritte danach
#[path = "../../core/src/arcfit.rs"]
#[allow(dead_code)]
mod arcfit;
#[path = "../../core/src/cutdata.rs"]
#[allow(dead_code)]
mod cutdata;
#[path = "../../core/src/toolmats.rs"]
mod toolmats;
#[path = "../../core/src/millcatalog.rs"]
mod millcatalog;
#[path = "../../core/src/cutorder.rs"]
#[allow(dead_code)]
mod cutorder;
#[path = "../../core/src/cutplan.rs"]
#[allow(dead_code)]
mod cutplan;
#[path = "../../core/src/panelplan.rs"]
mod panelplan;
#[path = "../../core/src/panelpage.rs"]
mod panelpage;
mod panelwin;
#[path = "../../core/src/feedadapt.rs"]
#[allow(dead_code)]
mod feedadapt;
#[path = "../../core/src/gcodefinish.rs"]
#[allow(dead_code)]
mod gcodefinish;
#[path = "../../core/src/curved.rs"]
mod curved;
#[path = "../../core/src/gcodelines.rs"]
#[allow(dead_code)]
mod gcodelines;
#[path = "../../core/src/inputs.rs"]
#[allow(dead_code)]
mod inputs;
#[path = "../../core/src/keepout.rs"]
#[allow(dead_code)]
mod keepout;
#[path = "../../core/src/lasergcode.rs"]
#[allow(dead_code)]
mod lasergcode;
#[path = "../../core/src/partorder.rs"]
mod partorder;
#[path = "../../core/src/laserjob.rs"]
#[allow(dead_code)]
mod laserjob;
#[path = "../../core/src/layercuts.rs"]
#[allow(dead_code)]
mod layercuts;
#[path = "../../core/src/magazine.rs"]
#[allow(dead_code)]
mod magazine;
#[path = "../../core/src/dragknife.rs"]
mod dragknife;
#[path = "../../core/src/millgcode.rs"]
#[allow(dead_code)]
mod millgcode;
#[path = "../../core/src/milljob.rs"]
#[allow(dead_code)]
mod milljob;
#[path = "../../core/src/milllead.rs"]
#[allow(dead_code)]
mod milllead;
#[path = "../../core/src/millmode.rs"]
mod millmode;
#[path = "../../core/src/onionskin.rs"]
#[allow(dead_code)]
mod onionskin;
#[path = "../../core/src/pathops.rs"]
#[allow(dead_code)]
mod pathops;
mod picker;
mod pickpics;
#[path = "../../core/src/plasmagcode.rs"]
#[allow(dead_code)]
mod plasmagcode;
#[path = "../../core/src/plasmajob.rs"]
#[allow(dead_code)]
mod plasmajob;
#[path = "../../core/src/plasmaspot.rs"]
#[allow(dead_code)]
mod plasmaspot;
#[path = "../../core/src/pocket.rs"]
#[allow(dead_code)]
mod pocket;
#[path = "../../core/src/pocketlink.rs"]
mod pocketlink;
#[path = "../../core/src/rotarywrap.rs"]
#[allow(dead_code)]
mod rotarywrap;
#[path = "../../core/src/fncfg.rs"]
mod fncfg;
#[path = "../../core/src/fnyaml.rs"]
#[allow(dead_code)]
mod fnyaml;
#[path = "../../core/src/spindlestart.rs"]
#[allow(dead_code)]
mod spindlestart;
#[path = "../../core/src/toolgroups.rs"]
mod toolgroups;
#[path = "../../core/src/startheight.rs"]
#[allow(dead_code)]
mod startheight;
#[path = "../../core/src/stockgrid.rs"]
#[allow(dead_code)]
mod stockgrid;
#[path = "../../core/src/twosided.rs"]
#[allow(dead_code)]
mod twosided;
#[path = "../../core/src/vcarveline.rs"]
#[allow(dead_code)]
mod vcarveline;
#[path = "../../core/src/vcarve.rs"]
#[allow(dead_code)]
mod vcarve;
// Bearbeiten-Befehle (editcmd.rs): dieselben Rechnungen wie die App
#[path = "../../core/src/shapeops.rs"]
#[allow(dead_code)]
mod shapeops;
#[path = "../../core/src/offsetopen.rs"]
#[allow(dead_code)]
mod offsetopen;
#[path = "../../core/src/layoutops.rs"]
#[allow(dead_code)]
mod layoutops;
#[path = "../../core/src/editops.rs"]
#[allow(dead_code)]
mod editops;
#[path = "../../core/src/stencilbridge.rs"]
#[allow(dead_code)]
mod stencilbridge;
// Start im Probestück (run.rs): Bohrzyklen umwandeln, Maschinengrenzen prüfen
#[path = "../../core/src/cycles.rs"]
#[allow(dead_code)]
mod cycles;
// Job fortsetzen ab einer Zeile (run.rs, runui.rs): Vorspann und Sprungmarken
#[path = "../../core/src/jobresume.rs"]
#[allow(dead_code)]
mod jobresume;
#[path = "../../core/src/softlimits.rs"]
#[allow(dead_code)]
mod softlimits;
// Bibliothek (libdata.rs): Drehmeißel, Fusion-360-Bibliotheken, ZIP – dieselben Rechnungen wie die App
#[path = "../../core/src/lathe.rs"]
#[allow(dead_code)]
mod lathe;
#[path = "../../core/src/lathein.rs"]
mod lathein;
#[path = "../../core/src/latheset.rs"]
#[allow(dead_code)]
mod latheset;
// Drehteil in 3D (lathe3d.rs): Materialstand und Netze (lathesim.rs), Futter/Reitstock/Meißel (lathemesh.rs der App)
#[path = "../../core/src/lathesim.rs"]
#[allow(dead_code)]
mod lathesim;
#[path = "../../core/src/toolmesh.rs"]
#[allow(dead_code)]
mod toolmesh;
#[path = "../../core/src/lathemesh.rs"]
#[allow(dead_code)]
mod lathemesh;
mod lathe3d;
#[path = "../../core/src/fusiontools.rs"]
#[allow(dead_code)]
mod fusiontools;
#[path = "../../core/src/sqliteread.rs"]
mod sqliteread;
#[path = "../../core/src/vectrictools.rs"]
mod vectrictools;
#[path = "../../core/src/zipread.rs"]
#[allow(dead_code)]
mod zipread;
#[path = "../../core/src/lathepresets.rs"]
#[allow(dead_code)]
mod lathepresets;
// Einrichten → Anschlüsse (setuptab.rs): Boards und Anschlusspläne der App
#[path = "../../core/src/boards.rs"]
#[allow(dead_code)]
mod boards;
// Einrichten → Programm, Maschinen-Assistent (progset.rs, machprof.rs, mwizwin.rs): Maschinen-Profile der App
#[path = "../../core/src/profiles.rs"]
mod profiles;
mod machprof;
mod mwizwin;
mod progset;
// gespeicherte G-Code-Datei für andere Steuerungen (Post-Prozessor) und die Rückprüfung
#[path = "../../core/src/postproc.rs"]
#[allow(dead_code)]
mod postproc;
#[path = "../../core/src/pathcheck.rs"]
#[allow(dead_code)]
mod pathcheck;
#[path = "../../core/src/posts.rs"]
#[allow(dead_code)]
mod posts;
#[path = "../../core/src/toolsplit.rs"]
#[allow(dead_code)]
mod toolsplit;
// Drehachse und zweiseitig fräsen im G-Code
#[path = "../../core/src/rotarystock.rs"]
#[allow(dead_code)]
mod rotarystock;
#[path = "../../core/src/twosidedjob.rs"]
#[allow(dead_code)]
mod twosidedjob;

// Bilder (picture.rs): Gravur-Rechnung, Bild-Rechnungen des Fensters und Nachzeichnen wie die App
#[path = "../../core/src/imgraster.rs"]
#[allow(dead_code)]
mod imgraster;
#[path = "../../core/src/imgscan.rs"]
mod imgscan;
#[path = "../../core/src/imgextra.rs"]
#[allow(dead_code)]
mod imgextra;
// Bild farbig nachzeichnen: jede Farbe eine eigene Form
#[path = "../../core/src/colortrace.rs"]
mod colortrace;
#[path = "../../core/src/imagetrace.rs"]
#[allow(dead_code)]
mod imagetrace;

// Bibliothek (libtab.rs): Bild des Fräsers, Belastung, Material-Vorlagen für Laser und Plasma – wie die App
#[path = "../../core/src/toolprofile.rs"]
#[allow(dead_code)]
mod toolprofile;
#[cfg(test)]
#[path = "../../core/src/toolsvg.rs"]
#[allow(dead_code)]
mod toolsvg;
#[path = "../../core/src/calcops.rs"]
#[allow(dead_code)]
mod calcops;
#[path = "../../core/src/heightmap.rs"]
#[allow(dead_code)]
mod heightmap;
#[path = "../../core/src/rules.rs"]
#[allow(dead_code)]
mod rules;
#[path = "../../core/src/laserpresets.rs"]
#[allow(dead_code)]
mod laserpresets;
#[path = "../../core/src/plasmapresets.rs"]
#[allow(dead_code)]
mod plasmapresets;
// Relief und 3D-Fräsen, Foto mit dem V-Stichel (reliefcam.rs, photocalc.rs): Rechnungen der App unverändert
#[path = "../../core/src/surfpat.rs"]
mod surfpat;
#[path = "../../core/src/warpgeo.rs"]
mod warpgeo;
#[path = "../../core/src/samplepics.rs"]
mod samplepics;
#[path = "../../core/src/relief.rs"]
#[allow(dead_code)]
mod relief;
#[path = "../../core/src/cam3d.rs"]
#[allow(dead_code)]
mod cam3d;
#[path = "../../core/src/twoside3d.rs"]
#[allow(dead_code)]
mod twoside3d;
#[path = "../../core/src/gcode3d.rs"]
#[allow(dead_code)]
mod gcode3d;
#[path = "../../core/src/photolines.rs"]
mod photolines;
#[path = "../../core/src/photovcarve.rs"]
#[allow(dead_code)]
mod photovcarve;
#[path = "../../core/src/facing.rs"]
#[allow(dead_code)]
mod facing;
mod photocalc;
mod photowin;
mod reliefbrush;
mod reliefbrushui;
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
#[path = "../../core/src/stlslice.rs"]
#[allow(dead_code)]
mod stlslice;
// einzelne Körper im Modell und überlappende vereinen (gehört zu stlslice.rs)
#[path = "../../core/src/meshbodies.rs"]
mod meshbodies;
#[path = "../../core/src/meshimport.rs"]
#[allow(dead_code)]
mod meshimport;
#[path = "../../core/src/meshmore.rs"]
mod meshmore;
#[path = "../../core/src/stlshade.rs"]
#[allow(dead_code)]
mod stlshade;
mod modelcore;
mod stlwin;
/// STEP-Dateien: OpenCascade (public/occt, WebAssembly) ohne Web-Ansicht, Auftrag im Hintergrund
mod stepjob;
mod stepocct;
mod wasmeh;
#[path = "../../core/src/undercut.rs"]
#[allow(dead_code)]
mod undercut;
mod modelcam;
// 3D-Fräsen eines Modells: Drehachse (rotary3d.rs), Flächen anklicken (facepick.rs) – Rechnungen der App unverändert
#[path = "../../core/src/rotary3d.rs"]
#[allow(dead_code)]
mod rotary3d;
#[path = "../../core/src/facepick.rs"]
#[allow(dead_code)]
mod facepick;
mod modelrot;
mod modelview;
mod modelwin;
// STL für den 3D-Druck (stlexport.rs): Körper und Datei rechnen die Module der App
#[path = "../../core/src/body3d.rs"]
#[allow(dead_code)]
mod body3d;
#[path = "../../core/src/solid.rs"]
#[allow(dead_code)]
mod solid;
#[path = "../../core/src/shellout.rs"]
#[allow(dead_code)]
mod shellout;
mod stlexport;
#[path = "../../core/src/meshlayers.rs"]
#[allow(dead_code)]
mod meshlayers;
#[path = "../../core/src/meshweave.rs"]
mod meshweave;
// Faltnetz (Bastelbogen) aus einem 3D-Modell
#[path = "../../core/src/meshfold.rs"]
mod meshfold;
// Deko-Aufsteller (Silhouette mit Lasche im Sockel)
#[path = "../../core/src/wing.rs"]
mod wing;
// Lochwand, LED-Schild, Ring-Skulptur, Ton-Bild und was sie gemeinsam haben
#[path = "../../core/src/flatkit.rs"]
mod flatkit;
#[path = "../../core/src/pegwall.rs"]
mod pegwall;
// Baukasten für Steck-Teile (Lage im Raum, Prüfung auf Zusammenstöße) und was daraus gebaut ist
#[path = "../../core/src/kit.rs"]
mod kit;
#[path = "../../core/src/phonestand.rs"]
mod phonestand;
#[path = "../../core/src/letterstencil.rs"]
mod letterstencil;
#[path = "../../core/src/percal.rs"]
mod percal;
#[path = "../../core/src/lamp.rs"]
mod lamp;
#[path = "../../core/src/gameboard.rs"]
mod gameboard;
#[path = "../../core/src/coatrack.rs"]
mod coatrack;
#[path = "../../core/src/tray.rs"]
mod tray;
#[path = "../../core/src/gardenhouse.rs"]
mod gardenhouse;
#[path = "../../core/src/clock.rs"]
mod clock;
#[path = "../../core/src/coasters.rs"]
mod coasters;
#[path = "../../core/src/growth.rs"]
mod growth;
#[path = "../../core/src/firebasket.rs"]
mod firebasket;
#[path = "../../core/src/stool.rs"]
mod stool;
#[path = "../../core/src/stake.rs"]
mod stake;
#[path = "../../core/src/motifs.rs"]
mod motifs;
#[path = "../../core/src/tierstand.rs"]
mod tierstand;
#[path = "../../core/src/tealight.rs"]
mod tealight;
#[path = "../../core/src/bookend.rs"]
mod bookend;
#[path = "../../core/src/winerack.rs"]
mod winerack;
#[path = "../../core/src/penholder.rs"]
mod penholder;
#[path = "../../core/src/cableclip.rs"]
mod cableclip;
#[path = "../../core/src/plantstand.rs"]
mod plantstand;
#[path = "../../core/src/marblerun.rs"]
mod marblerun;
#[path = "../../core/src/pinboard.rs"]
mod pinboard;
#[path = "../../core/src/slatlamp.rs"]
mod slatlamp;
#[path = "../../core/src/bitrack.rs"]
mod bitrack;
#[path = "../../core/src/growthtop.rs"]
mod growthtop;
#[path = "../../core/src/kidchair.rs"]
mod kidchair;
#[path = "../../core/src/cakestand.rs"]
mod cakestand;
#[path = "../../core/src/chargedock.rs"]
mod chargedock;
#[path = "../../core/src/robinbox.rs"]
mod robinbox;
#[path = "../../core/src/lantern.rs"]
mod lantern;
#[path = "../../core/src/moneysplit.rs"]
mod moneysplit;
#[path = "../../core/src/pendesk.rs"]
mod pendesk;
#[path = "../../core/src/sidekit.rs"]
mod sidekit;
#[path = "../../core/src/eggshelf.rs"]
mod eggshelf;
#[path = "../../core/src/pegloom.rs"]
mod pegloom;
#[path = "../../core/src/lapdock.rs"]
mod lapdock;
#[path = "../../core/src/pictureledge.rs"]
mod pictureledge;
#[path = "../../core/src/jewelwall.rs"]
mod jewelwall;
#[path = "../../core/src/napkinring.rs"]
mod napkinring;
#[path = "../../core/src/mandalashape.rs"]
mod mandalashape;
#[path = "../../core/src/phonewall.rs"]
mod phonewall;
#[path = "../../core/src/adventring.rs"]
mod adventring;
#[path = "../../core/src/plantmore.rs"]
mod plantmore;
#[path = "../../core/src/stakemore.rs"]
mod stakemore;
#[path = "../../core/src/traybox.rs"]
mod traybox;
#[path = "../../core/src/fourcube.rs"]
mod fourcube;
#[path = "../../core/src/diceplay.rs"]
mod diceplay;
#[path = "../../core/src/shelfkinds.rs"]
mod shelfkinds;
#[path = "../../core/src/booktrough.rs"]
mod booktrough;
#[path = "../../core/src/calwheel.rs"]
mod calwheel;
#[path = "../../core/src/windchime.rs"]
mod windchime;
#[path = "../../core/src/dicetower.rs"]
mod dicetower;
#[path = "../../core/src/placecard.rs"]
mod placecard;
#[path = "../../core/src/windspin.rs"]
mod windspin;
#[path = "../../core/src/moneybox.rs"]
mod moneybox;
#[path = "../../core/src/napkin.rs"]
mod napkin;
#[path = "../../core/src/lapstand.rs"]
mod lapstand;
#[path = "../../core/src/eggstand.rs"]
mod eggstand;
#[path = "../../core/src/loom.rs"]
mod loom;
#[path = "../../core/src/advent.rs"]
mod advent;
#[path = "../../core/src/adorn.rs"]
mod adorn;
#[path = "../../core/src/contours.rs"]
mod contours;
#[path = "../../core/src/signshape.rs"]
mod signshape;
#[path = "../../core/src/photoshape.rs"]
mod photoshape;
#[path = "../../core/src/symbols.rs"]
mod symbols;
#[path = "../../core/src/symbolmore.rs"]
mod symbolmore;
#[path = "../../core/src/puzzlejoin.rs"]
mod puzzlejoin;
#[path = "../../core/src/foldmore.rs"]
mod foldmore;
#[path = "../../core/src/hingemore.rs"]
mod hingemore;
#[path = "../../core/src/jointsmore.rs"]
mod jointsmore;
#[path = "../../core/src/moregames.rs"]
mod moregames;
#[path = "../../core/src/scalemore.rs"]
mod scalemore;
#[path = "../../core/src/animalshapes.rs"]
mod animalshapes;
#[path = "../../core/src/animals.rs"]
mod animals;
#[path = "../../core/src/vehicles.rs"]
mod vehicles;
#[path = "../../core/src/jewelstand.rs"]
mod jewelstand;
#[path = "../../core/src/rollholder.rs"]
mod rollholder;
#[path = "../../core/src/brain.rs"]
mod brain;
#[path = "../../core/src/village.rs"]
mod village;
#[path = "../../core/src/petbowl.rs"]
mod petbowl;
#[path = "../../core/src/cutboard.rs"]
mod cutboard;
#[path = "../../core/src/cleat.rs"]
mod cleat;
#[path = "../../core/src/shopgauge.rs"]
mod shopgauge;
#[path = "../../core/src/easel.rs"]
mod easel;
#[path = "../../core/src/spintop.rs"]
mod spintop;
#[path = "../../core/src/fourrow.rs"]
mod fourrow;
#[path = "../../core/src/candlearch.rs"]
mod candlearch;
#[path = "../../core/src/mobile.rs"]
mod mobile;
#[path = "../../core/src/trellis.rs"]
mod trellis;
#[path = "../../core/src/clamps.rs"]
mod clamps;
#[path = "../../core/src/headstand.rs"]
mod headstand;
#[path = "../../core/src/medalrack.rs"]
mod medalrack;
#[path = "../../core/src/sportshapes.rs"]
mod sportshapes;
#[path = "../../core/src/ledsign.rs"]
mod ledsign;
#[path = "../../core/src/tubecut.rs"]
mod tubecut;
#[path = "../../core/src/boxtube.rs"]
mod boxtube;
#[path = "../../core/src/rotaryband.rs"]
mod rotaryband;
#[path = "../../core/src/ringart.rs"]
mod ringart;
#[path = "../../core/src/soundart.rs"]
mod soundart;
#[path = "../../core/src/wordcollage.rs"]
mod wordcollage;
#[path = "../../core/src/standee.rs"]
mod standee;
// gedrehter Stab (Seil, Rillen, Vieleck, Stern) als 3D-Modell: Rechnung, Fenster twistwin.rs
#[path = "../../core/src/twistrod.rs"]
mod twistrod;
mod twistwin;
// Kantholz rund fräsen: aus einer eckigen Leiste wird an der Drehachse ein Rundstab, Fenster roundwin.rs
#[path = "../../core/src/roundbar.rs"]
mod roundbar;
mod roundwin;
// Plasma: Restgitter zerschneiden (Fenster scrapwin.rs), Testschnitte (Fenster ptestwin.rs)
#[path = "../../core/src/scrapcut.rs"]
mod scrapcut;
mod scrapwin;
#[path = "../../core/src/plasmatest.rs"]
mod plasmatest;
mod ptestwin;
// Generatoren für Blech: Schild aus einem Stück, Zaunfüllung, Flansche und Winkel
#[path = "../../core/src/onesign.rs"]
mod onesign;
#[path = "../../core/src/gatefill.rs"]
mod gatefill;
#[path = "../../core/src/metalpart.rs"]
mod metalpart;
// Schablone mit der Maschine abfahren (Fenster tracewin.rs)
#[path = "../../core/src/trace.rs"]
mod trace;
mod tracewin;
// Plasma mitten in der Kontur fortsetzen
#[path = "../../core/src/plasmaresume.rs"]
mod plasmaresume;
// Probelauf ohne Werkzeug
#[path = "../../core/src/dryrun.rs"]
mod dryrun;
// rechter Winkel: drei gemessene Abstände → wie schief X zu Y steht, Fenster squarewin.rs
#[path = "../../core/src/squareness.rs"]
mod squareness;
mod squarewin;
mod turnwin;
mod warmwin;
// Betriebsstunden, Laufzeit der Fräser, Wartung und Auftragsliste, Fenster upkeepwin.rs
#[path = "../../core/src/upkeep.rs"]
mod upkeep;
mod upkeepwin;
// Aufträge, die nacheinander dran sind (joblistui.rs)
#[path = "../../core/src/joblist.rs"]
mod joblist;
mod joblistui;
#[path = "../../core/src/livevals.rs"]
mod livevals;
mod livewin;
// Lamellen-Wand (Wandverkleidung aus geformten Lamellen auf einer Rückwand)
#[path = "../../core/src/slatpic.rs"]
mod slatpic;
#[path = "../../core/src/slatwall.rs"]
mod slatwall;
mod stllay;
// 3D-Modell reparieren und bearbeiten (meshedit.rs), kleiner 3D-Betrachter (meshview.rs) – Rechnung meshfix.rs der App
#[path = "../../core/src/meshfix.rs"]
#[allow(dead_code)]
mod meshfix;
mod meshview;
mod meshedit;
// 3D-Körper aus der Skizze (bodywin.rs), Befehle dieses Pakets (a6b.rs)
mod bodywin;
// zweiseitig fräsen: Einrichten, Rückseite, durchfräsen, prüfen (twowin.rs)
mod twowin;
// Fräsen und Lasern in einem Auftrag: Regeln und Bedienung
mod laserout;
mod laserview;
mod laserstep;
mod laserstepui;
// Laser folgt einem gewölbten Teil (curved.rs)
mod curvewin;
mod a6b;
mod rpjob;
mod rpsect;

// Lange Platte: fertiges Fräsprogramm in Abschnitte mit Passstiften teilen (longwin.rs)
#[path = "../../core/src/longboard.rs"]
#[allow(dead_code)]
mod longboard;
// Großes Teil in Stücke teilen (seamcore.rs, seamwin.rs)
#[path = "../../core/src/seamsplit.rs"]
#[allow(dead_code)]
mod seamsplit;
#[path = "../../core/src/splitpieces.rs"]
#[allow(dead_code)]
mod splitpieces;
#[path = "../../core/src/splitbeam.rs"]
#[allow(dead_code)]
mod splitbeam;
#[path = "../../core/src/genrun.rs"]
#[allow(dead_code)]
mod genrun;
#[path = "../../core/src/genresult.rs"]
#[allow(dead_code)]
mod genresult;
#[path = "../../core/src/linkedcopies.rs"]
#[allow(dead_code)]
mod linkedcopies;
#[path = "../../core/src/plotter.rs"]
#[allow(dead_code)]
mod plotter;
#[path = "../../core/src/plotset.rs"]
#[allow(dead_code)]
mod plotset;
// Senden an einen Schneideplotter (USB-Drucker oder serieller Port) – unverändert aus der App
#[path = "../../core/src/plotsend.rs"]
#[allow(dead_code)]
mod plotsend;

// Reiter „Auftrag“: Kosten, eigene Zeilen, Einrichteblatt, Export (costwin.rs, glineswin.rs, sheetwin.rs, exportwin.rs)
#[path = "../../core/src/setupsheet.rs"]
#[allow(dead_code)]
mod setupsheet;
#[path = "../../core/src/sheetpage.rs"]
#[allow(dead_code)]
mod sheetpage;
#[path = "../../core/src/vexport.rs"]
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
mod lbrnopen;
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
mod okwin;
mod handbook;
mod openfile;
mod winhelp;
/// Seiten und Bilder des Handbuchs
mod hbpages;
mod hbpics;
mod surfwin;
mod samplewin;
#[path = "../../core/src/bugrep.rs"]
mod bugrep;
#[path = "../../core/src/okreport.rs"]
mod okreport;
mod wifiscan;
mod cmdline;
mod cmdsearch;
mod ctxmenu;
mod dupwin;
mod lighttheme;
mod headmark;
mod press;
mod linelook;
mod examples;
mod startpage;
mod touchwin;
mod toolview;
// Platine fräsen (pcbcore.rs, pcbwin.rs): Lesen, Platine, Isolationsbahnen – dieselben Rechnungen wie die App
#[path = "../../core/src/pcbparse.rs"]
#[allow(dead_code)]
mod pcbparse;
#[path = "../../core/src/pcbiso.rs"]
#[allow(dead_code)]
mod pcbiso;
#[path = "../../core/src/pcbjob.rs"]
#[allow(dead_code)]
mod pcbjob;
mod pcbcore;
mod pcbwin;
mod imgtools;
// Werkstatt-Geräte mit dem Job schalten (workshopwin.rs) – Rechnung und Senden der App
#[path = "../../core/src/camfetch.rs"]
#[allow(dead_code)]
mod camfetch;
#[path = "../../core/src/workshop.rs"]
#[allow(dead_code)]
mod workshop;
mod workshopwin;
mod a9;
mod a9b;
mod linked;
// mm/Zoll: Rechnen und Lesen getippter Längen wie die App (unitfld.rs)
#[path = "../../core/src/units.rs"]
#[allow(dead_code)]
mod units;
mod unitfld;
mod unittpl;
// Zeichnung neu einlesen (reimpwin.rs): Plan und Ausführen wie die App
#[path = "../../core/src/reimport.rs"]
#[allow(dead_code)]
mod reimport;
#[path = "../../core/src/reimportapply.rs"]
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
#[path = "../../core/src/fonts.rs"]
#[allow(dead_code)]
mod fonts;
#[path = "../../core/src/fonttable.rs"]
#[allow(dead_code)]
mod fonttable;

mod fontlib;
// eigene Schriften: Aufbewahren wie die App, im Ordner des Probestücks (userfonts.rs)
#[path = "../../core/src/user_fonts.rs"]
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
#[path = "../../core/src/nodedefs.rs"]
#[allow(dead_code)]
mod nodedefs;
#[path = "../../core/src/noderules.rs"]
#[allow(dead_code)]
mod noderules;
#[path = "../../core/src/nodegraph.rs"]
#[allow(dead_code)]
mod nodegraph;
mod ngcalc;
mod ngwin;
// Extras → Verbindungsstege: Stege und Zusammenschieben aus der App (joinstrips.rs braucht nest.rs)
#[path = "../../core/src/joinstrips.rs"]
#[allow(dead_code)]
mod joinstrips;
#[path = "../../core/src/nest.rs"]
#[allow(dead_code)]
mod nest;
#[path = "../../core/src/nestprep.rs"]
#[allow(dead_code)]
mod nestprep;
#[path = "../../core/src/bedmode.rs"]
#[allow(dead_code)]
mod bedmode;
mod nestwin;
mod par;
#[path = "../../core/src/roundbit.rs"]
mod roundbit;
#[path = "../../core/src/tslot.rs"]
mod tslot;
#[path = "../../core/src/carvesim.rs"]
#[allow(dead_code)]
mod carvesim;
#[path = "../../core/src/deco.rs"]
#[allow(dead_code)]
mod deco;
mod texwin;
mod stripswin;
mod nameswin;
mod calcnum;
// Extras → Seriennummern: Platzhalter und CSV aus der App (serialtext.rs braucht js_trim aus wifiplan.rs)
#[path = "../../core/src/serialtext.rs"]
#[allow(dead_code)]
mod serialtext;
#[path = "../../core/src/wifiplan.rs"]
#[allow(dead_code)]
mod wifiplan;
mod serialwin;
mod pcwin;
mod facewin;
mod shapelibwin;
mod imgview;
mod imgwin;
mod colorwin;
mod plinewin;
mod mach;
mod machtab;
// Frequenzumrichter (Modbus RTU/TCP) im Reiter Maschine → Werkzeug: Verbindung und Register aus der App (vfd.rs, modbus.rs),
// Felder/Anzeige aus core/src/vfdui.rs (braucht rightpanel.rs für die Vorlage), Ablauf vfdlink.rs, Abschnitt vfdtab.rs
#[path = "../../core/src/modbus.rs"]
#[allow(dead_code)]
mod modbus;
#[path = "../../core/src/vfd.rs"]
#[allow(dead_code)]
mod vfd;
#[path = "../../core/src/rightpanel.rs"]
#[allow(dead_code)]
mod rightpanel;
#[path = "../../core/src/vfdui.rs"]
#[allow(dead_code)]
mod vfdui;
mod vfdlink;
mod vfdtab;
// Eingänge (Lämpchen), Endschalter testen, M119 (wie src-ui/pinh.rs)
mod pintab;
// Position & Job: Rahmen abfahren, Auftrag hier starten (wie src-ui/jobtoolw.rs)
mod chkrun;
mod jobcheck;
#[path = "../../core/src/cutout.rs"]
mod cutout;
mod cutoutwin;
#[path = "../../core/src/drawcheck.rs"]
mod drawcheck;
#[path = "../../core/src/drawmore.rs"]
mod drawmore;
mod drawlook;
mod checkwin;
mod cmdgate;
mod connhelp;
mod demojob;
mod depthimg;
mod filedlg;
mod hidden;
mod jobstale;
mod jobtools;
mod framelight;
mod splitask;
mod startgate;
mod steplimit;
mod stickout;
// Antasten, X/Y antasten, Koordinatensysteme, Kamera-Nullpunkt, Nullfahrt (probeio.rs, probetab.rs) – Rechnungen der App
#[path = "../../core/src/xyprobe.rs"]
mod xyprobe;
// schief liegendes Teil: Winkel messen, fertigen G-Code beim Start mitdrehen (run.rs, turnwin.rs)
#[path = "../../core/src/warmup.rs"]
mod warmup;
#[path = "../../core/src/turnjob.rs"]
mod turnjob;
#[path = "../../core/src/cameraoffset.rs"]
#[allow(dead_code)]
mod cameraoffset;
// Kamera: Bild der IP-Kamera, Fadenkreuz, Ausrichten (camcore.rs Rechnung, camwin.rs Fenster) – Mathematik der App
#[path = "../../core/src/cameramath.rs"]
#[allow(dead_code)]
mod cameramath;
mod camcore;
mod camwin;
// Video aufnehmen (MJPEG-AVI in reinem Rust) und Material erkennen (materialdetect.rs der App)
mod camrec;
#[path = "../../core/src/lapse.rs"]
mod lapse;
#[path = "../../core/src/materialdetect.rs"]
#[allow(dead_code)]
mod materialdetect;
mod matwin;
// USB-Kamera (nokhwa) und Kamerabild unter der Zeichnung
mod camunder;
mod usbcam;
#[path = "../../core/src/tcread.rs"]
#[allow(dead_code)]
mod tcread;
#[path = "../../core/src/camwin.rs"]
#[allow(dead_code)]
mod camcalc;
#[path = "../../core/src/zerohome.rs"]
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
#[path = "../../core/src/halinfo.rs"]
#[allow(dead_code)]
mod halinfo;
mod tctab;
// Paket B4: feste Spannplätze (places.rs der App, placeswin.rs)
#[path = "../../core/src/places.rs"]
#[allow(dead_code)]
mod places;
mod placeswin;
// Paket B4: Gamepad-Fahren (gamepad.rs + jogrules.rs der App, gpadio.rs Takt, gpadwin.rs Abschnitt)
#[path = "../../core/src/gamepad.rs"]
mod gamepad;
#[path = "../../core/src/jogrules.rs"]
#[allow(dead_code)]
mod jogrules;
mod gpadio;
mod gpadwin;
// Paket B4: überwachter Ordner (watchdir.rs der App, watchwin.rs) und Reiter Maschine → Extras
#[path = "../../core/src/watchdir.rs"]
#[allow(dead_code)]
mod watchdir;
mod watchwin;
// Paket B4: Job auf der SD-Karte des Boards (sdjob.rs der App, sdcard.rs)
#[path = "../../core/src/sdjob.rs"]
mod sdjob;
mod sdcard;
// Dateien auf der Karte: Protokoll (sdfiles.rs) und Fenster (sdwin.rs)
mod sdfiles;
mod sdwin;
#[path = "../../core/src/remote.rs"]
#[allow(dead_code)]
mod remote;
mod phonewin;
#[path = "../../core/src/toolnote.rs"]
#[allow(dead_code)]
mod toolnote;
#[cfg(test)]
mod fakegrbl;
// Paket B3: Makros, Spindel/Laser-Test, Tastatur-Fahren und Achsen A–C (macros.rs, macrotab.rs, spindle.rs, jogkeys.rs)
#[path = "../../core/src/macrocalc.rs"]
mod macrocalc;
#[path = "../../core/src/laserfire.rs"]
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
mod shipnames;
mod libpresets;
mod catalogwin;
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
/// mehrere Projekte gleichzeitig offen
mod ptabs;
// Werkstatt-Sync (sync.rs/synch.rs/lsync.rs der App): Abgleich libsync.rs, Sicherung über store.rs
#[path = "../../core/src/store.rs"]
#[allow(dead_code)]
mod store;
#[path = "../../core/src/libsync.rs"]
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
mod warp;
mod warpwin;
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
mod simcut;
mod simmatview;
mod simrig;
mod stockmesh;
// Maschine in der Material-Ansicht der Simulation (Bett, Pratzen, Portal, Laserkopf, Brenner)
#[path = "../../core/src/machmesh.rs"]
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
mod bandview;
mod tabtool;
#[path = "../../core/src/remnants.rs"]
#[allow(dead_code)]
mod remnants;
#[path = "../../core/src/simcarve.rs"]
#[allow(dead_code)]
mod simcarve;
#[path = "../../core/src/rotarysim.rs"]
#[allow(dead_code)]
mod rotarysim;
#[path = "../../core/src/carvetools.rs"]
#[allow(dead_code)]
mod carvetools;
mod matview;
#[path = "../../core/src/mattable.rs"]
#[allow(dead_code)]
mod mattable;
// 3D-Ansicht (view3dwin.rs): Körper, rundes Teil und Fräsergebnis wie die App
#[path = "../../core/src/partsmesh.rs"]
#[allow(dead_code)]
mod partsmesh;
#[path = "../../core/src/carvemesh.rs"]
#[allow(dead_code)]
mod carvemesh;
#[path = "../../core/src/carvescene.rs"]
#[allow(dead_code)]
mod carvescene;
mod view3dwin;
// Würfel zum Drehen der 3D-Ansichten
mod viewcube;
mod simtab;
// Simulation: G-Code bearbeiten (simw.rs/jobrun.rs der App) und G-Code nachschlagen (Liste aus core/src/gcoderef.rs)
mod simedit;
#[path = "../../core/src/gcoderef.rs"]
mod gcoderef;
mod grefwin;
mod connauto;
mod texts;
/// Updates ohne Tauri; die Kopie der AppImage ist derselbe Code wie in der App
mod updater;
mod updwin;
#[path = "../../core/src/updatefiles.rs"]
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
mod uifont;
mod uiscale;
mod controls;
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
    eframe::icon_data::from_png_bytes(include_bytes!("../icons/icon.png")).unwrap_or_default()
}

fn window_look(v: egui::ViewportBuilder) -> egui::ViewportBuilder {
    let v = v.with_icon(program_icon(&std::env::current_exe().unwrap_or_default()));
    // Bilder für Webseite und README (tools/website/shots.py): immer auf dem Hauptbildschirm, sonst hängt ihre Größe davon ab,
    // auf welchem Bildschirm sich das Fenster gerade öffnet
    // Bild für die Webseite oder zum Prüfen: feste Stelle, auf Wunsch andere Größe (`CNC_NATIVE_SIZE=980x600`)
    let v = if std::env::var_os("CNC_NATIVE_SHOT").is_some() {
        let size = std::env::var("CNC_NATIVE_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse().ok()?])));
        let v = v.with_position([40.0, 40.0]);
        if let Some(size) = size { v.with_inner_size(size) } else { v }
    } else {
        v
    };
    // Linux: so findet der Schreibtisch den Menü-Eintrag zum Fenster (StartupWMClass im Paket) und damit das Symbol
    if cfg!(target_os = "linux") { v.with_app_id(updater::flatpak().unwrap_or_else(|| "cnc-craft".into())) } else { v }
}

#[cfg(target_os = "macos")]
#[global_allocator]
static MEMORY: memback::Memory = memback::Memory;

/// Start des Programms (nur zum Messen, pagelook.rs)
pub static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn main() -> eframe::Result {
    let _ = START.set(std::time::Instant::now());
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
    // alte Rechner: OpenGL, wenn der normale Weg nicht ging (gpu.rs)
    let gl = gpu::begin();
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    if gl {
        setup.instance_descriptor.backends = wgpu::Backends::GL;
    }
    let options = eframe::NativeOptions {
        viewport: window_look(egui::ViewportBuilder::default().with_title("CNC Craft").with_inner_size([1440.0, 900.0]).with_min_inner_size([800.0, 500.0])),
        // fester Ort: sonst hinge er am Fenster-Namen (app_id in window_look)
        persistence_path: eframe::storage_dir(gpu::APP_ID).map(|d| d.join("app.ron")),
        // Schablone für die Füllung der Laser-Ebenen (view2d.rs), passt zu gpu::STENCIL
        depth_buffer: 0,
        stencil_buffer: 8,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(egui_wgpu::WgpuSetupCreateNew {
                power_preference: wgpu::PowerPreference::HighPerformance,
                native_adapter_selector: Some(gpu::selector(wanted.clone())),
                device_descriptor: std::sync::Arc::new(gpu::device),
                ..setup
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    let r = eframe::run_native(gpu::APP_ID, options, Box::new(move |cc| Ok(Box::new(App::new(cc, wanted, file)))));
    match &r {
        // noch einmal mit OpenGL; geht auch das nicht, sagt es ein Fenster des Systems statt still zu enden
        Err(_) if gpu::never_drew() && gpu::retry(gl) => Ok(()),
        Err(e) if gpu::never_drew() => {
            let tx = Texts::new(&progset::start_lang().unwrap_or_else(texts::system_lang));
            rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("CNC Craft").set_description(tx.tv("nat.gpuFail", &[("err", e.to_string())])).show();
            r
        }
        _ => r,
    }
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
    /// Auswahlfenster für Generatoren und Extras (picker.rs)
    pick: picker::Picker,
    /// Fenster „Projekt einfügen“ (insertproj.rs)
    ins_ask: Option<insertproj::Ask>,
    lbrn: lbrnopen::Reading,
    /// Fenster der Extras-Tafel (extras.rs)
    ex: extras::ExWin,
    upkeep: upkeepwin::Upkeep,
    /// Auftragsliste (joblistui.rs)
    jl: joblistui::JobList,
    live: livewin::Live,
    /// Ansicht für Touch-Bildschirme (touchwin.rs)
    touch: touchwin::Touch,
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
    /// die anderen offenen Projekte (ptabs.rs)
    tabs: ptabs::Tabs,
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
            pick: Default::default(),
            ins_ask: None,
            lbrn: Default::default(),
            ex: extras::ExWin::default(),
            upkeep: upkeepwin::Upkeep::default(),
            jl: Default::default(),
            live: livewin::Live::default(),
            touch: touchwin::Touch::default(),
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
            tabs: Default::default(),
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
        self.view.set_fills(look.fills(self.project.shapes(), &drawlayers::Paint::of(&self.project)));
        self.view.zones = project::keep_zones(self.project.shapes());
    }

    /// Import: Dateien wählen (alle Formate, die das Probestück kann) und einlesen
    fn import_dialog(&mut self) {
        let vector = import::dialog_exts(&import::VECTOR);
        let gcode = import::dialog_exts(&import::GCODE);
        let image = import::dialog_exts(&import::IMAGE);
        let model = import::dialog_exts(&modelcore::EXTS);
        let all: Vec<String> = vector.iter().chain(&image).chain(&model).chain(&gcode).cloned().chain(import::dialog_exts(&["cncc", "lbrn2", "lbrn"])).collect();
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
            .add_filter(self.tx.t("lb.filter"), &list(&import::dialog_exts(&lbrnopen::EXTS)))
            .pick_files();
        for p in files.unwrap_or_default() {
            self.import_path(p);
        }
    }

    /// Eine Datei einlesen (Dialog oder Ziehen ins Fenster): .cncc und LightBurn-Dateien öffnen das Projekt, sonst werden Formen eingefügt
    fn import_path(&mut self, p: PathBuf) {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if import::ext_of(&name) == "cncc" || lbrnopen::is_file(&name) {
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
            crate::controls::radio_value(ui, &mut choice, None, tx.t("nat.gpuAuto"));
            let mut seen = std::collections::BTreeSet::new();
            for a in &self.gpu_list {
                if !seen.insert(a.name.clone()) {
                    continue;
                }
                let text = format!("{} – {} ({})", a.name, tx.t(gpu::kind_key(a.device_type)), a.backend);
                crate::controls::radio_value(ui, &mut choice, Some(a.name.clone()), text);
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
        // zweites Bild: das erste ist also angekommen
        if ctx.cumulative_frame_nr() == 2 {
            gpu::drawn();
        }
        self.ui_zoom(&ctx);
        let (room, middle) = self.window_room(ctx.content_rect());
        theme::set_room(room, middle);
        calcnum::tab_selects(&ctx);
        viewcube::set_labels(&ctx, &self.tx);
        self.lib_sync();
        self.safe_frame(&ctx);
        self.machine_poll(&ctx);
        self.awake_frame();
        self.probe_poll(&ctx);
        self.tc_poll(&ctx);
        self.spindle_poll(&ctx);
        self.light_poll(&ctx);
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
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| if self.touch.on { self.touch_page(ui) } else { self.shell(ui) });
        self.slots_frame(&ctx);
        let mode = self.project.bed_mode(self.project.active).to_string();
        let gctx = gearwin::Ctx { mill: !matches!(mode.as_str(), "laser" | "plasma" | "plotter"), tool: None, mode: mode.clone(), bed: self.project.bed };
        if let Some(p) = self.gear.ui(&ctx, &self.tx, &gctx) {
            let names = gearwin::labels(&self.tx, &p.o, &p.r);
            let layer = self.project.cut_layer();
            let shapes = match &p.stamped {
                // mit Symbolen: wie die anderen Generatoren (gleiche Reihe, Symbole auf ihre Ebenen)
                Some(out) => {
                    let mut out = out.clone();
                    for (part, name) in out.parts.iter_mut().zip(names.iter().cycle()) {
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
            let k = p.stamped.as_ref().map_or_else(|| p.r["parts"].as_array().map_or(0, |a| a.len()), |o| o.parts.len());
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
        if self.gens.is_open() {
            self.gens.set_bit(self.std_bit());
        }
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
                self.tube_axis(p.kind, &p.settings, &mode);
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
        self.look_frames(&ctx, frame);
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
        // Zeitraffer eines Auftrags fertig machen (camwin.rs)
        self.lapse_exit();
        // letzte Minuten buchen (upkeepwin.rs)
        self.upkeep_exit();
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
