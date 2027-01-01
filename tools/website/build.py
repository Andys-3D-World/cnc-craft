# CNC Craft – Webseite erzeugen (GitHub Pages, Ordner docs/)
# Aufruf:  python3 tools/website/build.py docs
# Schreibt docs/index.html (Englisch), docs/de/index.html (Deutsch), docs/sitemap.xml und die Seite „Getestete Maschinen“ (machines.py).
# Texte der Seite stehen unten in T; CSS kommt aus docs/assets/site.css und wird in die Seiten eingebettet.
# Bilder: docs/assets/img/<de|en>/<name>-<480|960|1800>.webp (tools/website/shots.py, dann pictures.py)
import json, os, sys
OUT = sys.argv[1]
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import greeting   # small greetings on holidays, shown by date in the browser
import machines   # page "Tested machines"
# Knopf für Linux: bleibt versteckt, bis das neueste Release ein Flatpak hat (site.js); Paketquelle: .github/workflows/pages.yml
FLATPAK = '<a data-flatpak hidden href="/cnc-craft/flatpak/cnc-craft.flatpakref">⬇ {}</a>'
SITE = "https://andys-3d-world.github.io/cnc-craft/"
GH = "https://github.com/Andys-3D-World/cnc-craft"
REL = GH + "/releases/latest"
# Funktionen, die schon auf main sind, aber noch in keiner Version stecken: beim Release beide Texte leeren ("")
SOON = {"en": "", "de": ""}

T = {
 "en": dict(
  base="", path="", ogimg="assets/og-en.png", shots="en",
  title="CNC Craft – free software for laser engravers, CNC routers & plasma cutters",
  desc="Free, open-source software for laser engravers, CNC routers and plasma cutters: design, CAM and machine control in one app. GRBL, grblHAL, FluidNC, Marlin, Ruida, K40. macOS, Windows, Linux.",
  nav=["Features", "Screenshots", "Download", "FAQ"], langlink=("de/", "Deutsch"),
  h1='Laser, CNC router &amp; plasma.<br><span>One free app.</span>',
  sub="Design, CAM and machine control in one program – no more switching between three programs. Open source, no subscription, no account.",
  chips=["100 % free", "Open source (GPL-3.0)", "macOS · Windows · Linux", "11 languages"],
  dl="Download", dlmac="Download for Mac", dlwin="Download for Windows", dllinux="Download for Linux (AppImage)",
  gh="★ Star on GitHub", note="Version", notemac="Mac with Apple chip (M1–M4). Intel Mac: see Download below.",
  notewin="Windows 10/11, 64-bit", notelinux="Other formats (.deb, .rpm): see Download below.",
  heroalt="CNC Craft with a drawing and router toolpaths",
  fh="Everything from drawing to the finished part", fl="Draw or import, create toolpaths, check the simulation and send the job – without switching between programs.",
  feats=[
   ("✏️", "Design &amp; import", "Draw shapes, text and Bézier curves or import SVG, DXF, PDF, EPS, PLT, LightBurn projects, images and 3D models (STL, 3MF, OBJ, PLY, GLB, STEP). Trace pictures, every colour as its own shape."),
   ("🖼️", "Image engraving", "Photos for the laser: 14 engraving styles (photo, lines, dot screen, newspaper, spiral …), auto enhance, cut out the background, or a photo drawn with real lines."),
   ("🧩", "91 generators", "Ready-made projects in a window with search and pictures: 35 kinds of boxes with finger joints, also put together by yourself in a plan, lamps, phone, laptop and headphone stands, coat racks, wine racks, clocks, money boxes, marble runs, slot-together animals, vehicles and game boards, village houses with lights, cutting boards, garden houses and wind spinners, decorations for every occasion, photo frames, gears, wood joints, names, signs, tubes cut to fit and more. With a 3D view in real materials: lids, doors and drawers open with a click."),
   ("🦕", "Kits from 3D models", "Turn an STL into slot-together ribs, stacked layers, a wall picture or papercraft to cut out and fold."),
   ("📤", "Export", "Save your drawing as SVG (with Inkscape layers), DXF, PDF or PLT – the whole drawing or just the selection."),
   ("✂️", "Shape tools", "Combine, subtract and split shapes, bend text and logos, round corners, pattern fill, dimensions that stay attached and a right-click menu on the canvas."),
   ("🗂️", "Several beds", "Several projects open at once, each with many beds – like in a slicer. Each bed can have its own machine type: laser, router, plasma, lathe or plotter."),
   ("📐", "Like in CAD", "Type exact sizes while drawing, command line, snap points and sketch constraints, simple 3D bodies – and a drawing area in 3D."),
   ("🔗", "Node graph", "Connect ready-made blocks to a workflow you can use again and again, with templates to start from."),
   ("🛠️", "CAM for CNC routers", "Outside, inside, pocket, adaptive clearing, V-carve &amp; inlay, holding tabs, onion skin, dogbones, rounded edges, T-slots and keyholes, two-sided milling, drilling and thread milling, with a tool library sorted by material."),
   ("🧊", "3D milling", "Rough and finish 3D models from STL, tool change with tool length measurement, probing, crooked sheets and height map."),
   ("🌀", "Rotary axis", "Laser and router on round parts: engrave tumblers, mill contours and pockets around a cylinder, or a 3D model all around or from several sides. Square tubes with cuts around the corners."),
   ("🔦", "Laser layers", "Fill, line and cut with their own power and speed, lead-ins and cut width compensation – like layers in LightBurn. Each layer can be switched off."),
   ("🔥", "Plasma cutting", "Kerf compensation, lead-ins, pierce points, test cuts, small holes, sheet height probing, torch height control (THC) and resuming in the middle of a cut."),
   ("🖊️", "Plotters", "Cutting plotters with a drag knife and pen plotters, over HPGL or G-code."),
   ("🔩", "Lathe (first stage)", "Facing, roughing, finishing, grooves, drilling, boring, threads and parting off from half a contour. Not tried on a real lathe yet – testers welcome."),
   ("🎬", "3D simulation", "Watch the material being milled away with cutter and spindle, laser burn marks and cuts, plasma kerf – also on the rotary axis. Section view, collision warnings, time, cost and G-code editor, smooth even with millions of moves."),
   ("🪵", "29 materials", "See your job on birch, oak, plywood, MDF, acrylic, raw or anodized aluminium, brass, stainless steel, slate and more – milled anodized aluminium turns bare silver, just like in real life."),
   ("🔌", "Machine control", "GRBL, grblHAL, FluidNC, Grbl_ESP32 via USB or Wi-Fi, Marlin, Ruida (CO₂) and K40. Several machines at once, dry run, job list, and a view with large buttons for a touch screen."),
   ("📷", "Camera", "USB or IP camera: watch the job, make a time lapse and place your design on the live image of the workpiece."),
   ("📶", "Wi-Fi setup", "Find machines on the network and set up the board's Wi-Fi right from the app."),
   ("⚙️", "Board tools", "Machine settings ($$) explained in plain words, flash firmware (ESP32, Arduino, grblHAL .zip) and wiring diagrams with jumpers, DIP switches and external drivers."),
   ("♻️", "Sheets &amp; offcuts", "A cutting plan spreads a parts list over as few sheets as possible. Used areas are remembered – parts placed on them are not cut again."),
   ("📖", "Manual inside", "168 pages with pictures in 11 languages, with a search. A “?” in the windows opens the right page."),
   ("🤖", "AI access – optional", "Claude can draw in the running program: shapes, generators, node graphs. Designs only, never the machine, and off until you switch it on."),
   ("🔒", "Private", "No telemetry, no account, no cloud. Your drawings stay on your computer – only the AI access, if you switch it on, passes drawings on."),
   ("🔄", "Updates in the app", "One click to update – signed updates straight from GitHub.")],
  nh="New in 0.7", nl='0.7.4 tells you when a cutter does not fit: too thick for a hole, or for the gaps between gear teeth. Milling a circuit board has its own window, long calculations no longer stop the program, and large drawings are much faster. 0.7.3 lets the laser finish part by part, gave laser layers an eye, a lock and opacity, and made undo work across several beds. 0.7.2 brought one big collection of outlines, patterns and symbols for all generators, and 11 languages. 0.7.1 before it brought 16 new generators, from vehicles and village houses to a cutting board and workpiece clamps, cards in every generator for your own text, patterns and several copies, five drawing tools and drawing layers with their own colours. It is a beta. The machines that already run with CNC Craft are under <a href="machines.html">Tested machines</a>; what is new in 0.7 has only been tried on the computer and against simulated boards so far. Please cut a small test piece first. Older versions are under <a href="' + GH + '/releases">Releases</a>.',
  news=[("new/picker-en.jpg", "91 generators with search and pictures"), ("new/loco-en.jpg", "Vehicles with wheels that turn"),
        ("new/village-en.jpg", "Village houses with room for a light"), ("new/arch-en.jpg", "Candle arches with landscapes behind each other"),
        ("new/kitlay-en.jpg", "Put a box together yourself in a plan"), ("new/section-en.jpg", "Section view: cut the milled part open")],
  gall="Some of the generators",
  nlink="All changes",
  gens=[("boxgen", "Boxes, 35 kinds"), ("cabinet", "Cabinets with drawers &amp; doors"), ("chest", "Treasure chests"), ("shapebox", "Boxes in any shape"),
        ("standee", "Standing decorations"), ("layerornament", "Layered ornaments"), ("shadowbox", "Shadow boxes"), ("slotornament", "3D slot ornaments"),
        ("ornament", "Decoration ornaments"), ("namegen", "Names"), ("birth", "Birth letters"), ("family", "Family decorations"), ("lettertopper", "Letter toppers"),
        ("frame", "Photo frames"), ("birdhouse", "Birdhouses"), ("candyholder", "Candy holders"), ("foldbox", "Folding boxes"),
        ("gear", "Gears &amp; pulleys"), ("hinge", "Living hinges"), ("joint", "Wood joints"), ("vent", "Vent grilles"), ("mandala", "Mandalas"),
        ("puzzle", "Puzzles"), ("scale", "Rulers &amp; clock faces"), ("qrcode", "QR codes"), ("keychain", "Keychains"), ("label", "Labels"),
        ("lamp", "Lamps"), ("wallclock", "Wall clocks"), ("phonestand", "Phone stands"), ("coatrack", "Coat racks"), ("winerack", "Wine racks"), ("moneybox", "Money boxes"),
        ("marblerun", "Marble runs"), ("gameboard", "Game boards"), ("dicetower", "Dice towers"), ("animals", "Slot-together animals"), ("loom", "Weaving looms"), ("laptopstand", "Laptop stands"), ("eggstand", "Egg holders"), ("adventcal", "Advent calendars"), ("vehicle", "Vehicles"), ("spintop", "Spinning tops"), ("fourrow", "Four in a row"), ("braingame", "Brain teasers"), ("villagehouse", "Village houses"), ("candlearch", "Candle arches"), ("mobile", "Mobiles"), ("cutboard", "Cutting boards"), ("petbowl", "Pet bowl stands"), ("jewelstand", "Jewellery stands"), ("rollholder", "Roll holders"), ("cleat", "Tool holders for a wall rail"), ("easel", "Book stands &amp; easels"), ("shopgauge", "Workshop gauges"), ("clampkit", "Workpiece clamps"), ("trellis", "Trellises"), ("gardenhouse", "Insect hotels &amp; bird feeders"), ("windspinner", "Wind spinners"), ("firebasket", "Fire baskets (plasma)")],
  ch="Built for makers", cl="CNC Craft combines what usually needs three programs:",
  cmp=["Design", "CAM", "Machine control", "CNC Craft"],
  sh="Screenshots", sl="Click a picture to enlarge it. The pictures show the current development version, straight from the program.",
  shotlist=[("01-design-router", "Design &amp; CAM", "drawing with router toolpaths"), ("02-simulation", "Simulation", "watch the material being milled away"),
            ("03-laser", "Laser", "layers for engraving and cutting"), ("04-plasma", "Plasma", "cuts, pierce points and lead-ins"),
            ("05-wiring", "Wiring diagram", "jumpers for microsteps and a second Y motor"),
            ("06-mks-max", "MKS DLC32 MAX", "drawn like the real board, original connector colors"),
            ("07-external-drivers", "External drivers", "TB6600 / DM542 wiring – hover a wire to highlight it"),
            ("08-image-engraving", "Image engraving", "original and engraving side by side, auto enhance"),
            ("09-material-view", "Material preview", "how the job will look on slate"),
            ("10-shape-tools", "Shape tools", "offset, array, text on path and more in one menu"),
            ("11-beds", "Several beds", "three beds in one project, each with its own machine type"),
            ("12-design-3d", "Design in 3D", "draw on the material, with the milled result"),
            ("13-lathe", "Lathe", "first stage, not tried on a real lathe yet"),
            ("14-node-graph", "Node graph", "reusable workflows"),
            ("15-boxes-3d", "Boxes in 3D", "a treasure chest with a bent lid, opened with a click"),
            ("16-standing-decoration", "Standing decorations", "14 occasions, with your own names"),
            ("17-manual", "Manual", "168 pages with pictures, in the program")],
  dh="Download", dlead='Free for everyone. Latest version: <b data-version>see GitHub</b>. All files and older versions are on <a href="' + GH + '/releases">GitHub Releases</a>.',
  flatpak="Flatpak – one click, updates by itself",
  dcards=[("🍎 macOS", [("mac-arm", "Apple chip (M1–M4) · .dmg"), ("mac-intel", "Intel · .dmg")], "Not signed by Apple yet: on the first start macOS says “not verified”. Then: System Settings → Privacy &amp; Security → “Open Anyway”."),
          ("🪟 Windows", [("win", "Installer · .exe"), ("win-msi", "Installer · .msi")], "If Windows SmartScreen warns: “More info” → “Run anyway”."),
          ("🐧 Linux", [("appimage", "AppImage"), ("deb", "Debian/Ubuntu · .deb"), ("rpm", "Fedora/openSUSE · .rpm")], "AppImage: make it executable and start it.")],
  safety=("⚠️ Safety first", ["Never leave a laser running unattended – wear laser safety glasses and keep a fire extinguisher ready.",
          "Every machine needs a real hardware emergency stop. The stop buttons in the software do not replace it.",
          "Test new jobs without a workpiece or at low power first. CNC Craft is beta software and comes without warranty."]),
  fh2="Frequently asked questions",
  faq=[("Is CNC Craft really free?", "Yes. CNC Craft is open source under the GPL-3.0 license. All features are free, there is no paid version and no subscription."),
       ("Which machines and controllers are supported?", "Laser engravers, CNC routers and plasma cutters with GRBL, grblHAL, FluidNC or Grbl_ESP32 (USB and Wi-Fi), Marlin, Ruida CO₂ controllers and K40 lasers (M2 Nano). See the <a href=\"machines.html\">tested machines</a>, with what works on them. You can add yours."),
       ("Is it a replacement for LightBurn or Estlcam?", "CNC Craft is a free alternative with a similar workflow: laser layers like in LightBurn, router toolpaths like in Estlcam and machine control like in OpenBuilds. It is not affiliated with these products."),
       ("Does it run on Mac and Linux?", "Yes – macOS (Apple chip and Intel), Windows 10/11 and Linux (AppImage, .deb, .rpm)."),
       ("Does CNC Craft use AI?", "Only if you want it to. There is an optional access for Claude that is switched off at first. It can draw and use the generators, but it can never move, connect or start a machine."),
       ("Is it still in development?", "Yes, CNC Craft is in beta and gets new features regularly. Bug reports and ideas are welcome on GitHub.")],
  suh="Support CNC Craft", sul="CNC Craft is free and stays free. If it helps you, you can support the development – or simply give it a star and tell others about it.",
  kofi="☕ Ko-fi", spons="💜 GitHub Sponsors", issues="🐞 Report a bug",
  foot=['Made by Andreas Piaszek – <a href="https://www.youtube.com/results?search_query=Andys+3D+World">Andys 3D World</a> on YouTube, TikTok and Instagram.',
        'Developed with the help of the AI tool <a href="https://claude.com/claude-code">Claude Code</a> by Anthropic; every change is reviewed. What has been tested on a real machine, and what has not yet, is stated in the <a href="' + GH + '/blob/main/CHANGELOG.md">changelog</a>. <a href="machines.html">Tested machines</a>.',
        'Free software under the <a href="' + GH + '/blob/main/LICENSE">GNU GPL v3</a>. <a href="{legal}">Privacy</a>: no tracking and no cookies on this page.{imprint}',
        'Product names (LightBurn, Estlcam, OpenBuilds, MKS, BIGTREETECH, Sienci, Arduino, Ruida …) belong to their owners and are only used to describe similar workflows and compatibility. CNC Craft is not affiliated with or endorsed by them.'],
 ),
 "de": dict(
  base="../", path="de/", ogimg="assets/og-de.png", shots="de",
  title="CNC Craft – kostenlose Software für Laser, CNC-Fräse und Plasma",
  desc="Kostenlose Open-Source-Software für Laser, CNC-Fräse und Plasma: Design, CAM und Maschinensteuerung in einem Programm. GRBL, grblHAL, FluidNC, Marlin, Ruida, K40. macOS, Windows, Linux.",
  nav=["Funktionen", "Bilder", "Download", "Fragen"], langlink=("../", "English"),
  h1='Laser, CNC-Fräse &amp; Plasma.<br><span>Ein kostenloses Programm.</span>',
  sub="Design, CAM und Maschinensteuerung in einem – kein Wechseln mehr zwischen drei Programmen. Open Source, ohne Abo, ohne Konto.",
  chips=["100 % kostenlos", "Open Source (GPL-3.0)", "macOS · Windows · Linux", "11 Sprachen"],
  dl="Herunterladen", dlmac="Für Mac herunterladen", dlwin="Für Windows herunterladen", dllinux="Für Linux herunterladen (AppImage)",
  gh="★ Stern auf GitHub", note="Version", notemac="Mac mit Apple-Chip (M1–M4). Intel-Mac: siehe Download weiter unten.",
  notewin="Windows 10/11, 64 Bit", notelinux="Andere Formate (.deb, .rpm): siehe Download weiter unten.",
  heroalt="CNC Craft mit Zeichnung und Fräsbahnen",
  fh="Alles von der Zeichnung bis zum fertigen Teil", fl="Zeichnen oder importieren, Bahnen erzeugen, Simulation prüfen und den Job senden – ohne zwischen Programmen zu wechseln.",
  feats=[
   ("✏️", "Zeichnen &amp; Importieren", "Formen, Text und Bézier-Kurven zeichnen oder SVG, DXF, PDF, EPS, PLT, LightBurn-Projekte, Bilder und 3D-Modelle (STL, 3MF, OBJ, PLY, GLB, STEP) laden. Bilder nachzeichnen, jede Farbe als eigene Form."),
   ("🖼️", "Bildgravur", "Fotos für den Laser: 14 Gravurtypen (Foto, Linien, Punktraster, Zeitung, Spirale …), automatisch verbessern, freistellen oder als echte Linien zeichnen."),
   ("🧩", "91 Generatoren", "Fertige Projekte in einem Fenster mit Suche und Bildern: 35 Arten von Kisten mit Fingerzinken, auch im Plan selbst zusammengestellt, Lampen, Handy-, Laptop- und Kopfhörerhalter, Garderoben, Weinregale, Uhren, Spardosen, Kugelbahnen, Stecktiere, Fahrzeuge und Spielbretter, Lichterhäuser, Schneidebretter, Gartenhäuser und Windspiele, Deko für jeden Anlass, Bilderrahmen, Zahnräder, Holzverbindungen, Namen, Schilder, passend geschnittene Rohre und mehr. Mit 3D-Ansicht in echten Materialien: Deckel, Türen und Schubladen gehen per Klick auf."),
   ("🦕", "Bausätze aus 3D-Modellen", "Aus einer STL-Datei werden Steck-Rippen, gestapelte Schichten, ein Wandbild oder ein Faltnetz zum Ausschneiden und Falten."),
   ("📤", "Exportieren", "Zeichnung als SVG (mit Inkscape-Ebenen), DXF, PDF oder PLT speichern – alles oder nur die Auswahl."),
   ("✂️", "Form-Werkzeuge", "Formen verbinden, abziehen und zerschneiden, Schrift und Logos biegen, Ecken abrunden, Musterfüllung, Maße, die mitwandern, und ein Rechtsklick-Menü auf der Arbeitsfläche."),
   ("🗂️", "Mehrere Betten", "Mehrere Projekte gleichzeitig offen, jedes mit vielen Betten – wie im Slicer. Jedes Bett kann seine eigene Maschinenart haben: Laser, Fräse, Plasma, Drehbank oder Plotter."),
   ("📐", "Wie im CAD", "Genaue Maße beim Zeichnen eintippen, Befehlszeile, Fangpunkte und Skizzen-Bedingungen, einfache 3D-Körper – und eine Zeichenfläche in 3D."),
   ("🔗", "Knoten-Editor", "Fertige Bausteine zu einem Ablauf verbinden, den du immer wieder benutzen kannst – mit Vorlagen zum Anfangen."),
   ("🛠️", "CAM für CNC-Fräsen", "Außen, innen, Tasche, adaptives Räumen, V-Carve &amp; Inlay, Haltestege, Zwiebelhaut, Dogbones, runde Kanten, T-Nuten und Schlüssellöcher, zweiseitig fräsen, Bohren und Gewindefräsen, mit einer Werkzeug-Bibliothek nach Material."),
   ("🧊", "3D-Fräsen", "3D-Modelle aus STL schruppen und schlichten, Werkzeugwechsel mit Längenmessung, Antasten, schief liegende Platten und Höhenkarte."),
   ("🌀", "Drehachse", "Laser und Fräse auf runden Teilen: Becher gravieren, Konturen und Taschen rund um einen Zylinder fräsen oder ein 3D-Modell rundherum bzw. von mehreren Seiten. Vierkantrohre mit Schnitten um die Ecken."),
   ("🔦", "Laser-Ebenen", "Füllen, Linie und Schneiden mit eigener Leistung und Geschwindigkeit, Freischnitt und Schnittbreiten-Ausgleich – wie Ebenen in LightBurn. Jede Ebene lässt sich abschalten."),
   ("🔥", "Plasmaschneiden", "Schnittspalt, Anfahrbahnen, Einstichpunkte, Testschnitte, kleine Löcher, Blechhöhe abtasten, Höhenregelung (THC) und Fortsetzen mitten im Schnitt."),
   ("🖊️", "Plotter", "Schneideplotter mit Schleppmesser und Stiftplotter, über HPGL oder G-Code."),
   ("🔩", "Drehbank (erste Stufe)", "Planen, Schruppen, Schlichten, Einstiche, Bohren, Ausdrehen, Gewinde und Abstechen aus einer halben Kontur. Noch an keiner echten Drehbank getestet – Tester willkommen."),
   ("🎬", "3D-Simulation", "Zusehen, wie das Material weggefräst wird – mit Fräser und Spindel –, Brandspuren und Schnitte vom Laser, Schnittspalt vom Plasma, auch auf der Drehachse. Schnittansicht, Kollisions-Warnungen, Zeit, Kosten und G-Code-Editor, flüssig auch bei Millionen Bewegungen."),
   ("🪵", "29 Materialien", "Den Job auf Birke, Eiche, Sperrholz, MDF, Acryl, rohem oder eloxiertem Alu, Messing, Edelstahl, Schiefer und mehr sehen – gefrästes eloxiertes Alu wird blank silbern, wie in echt."),
   ("🔌", "Maschinensteuerung", "GRBL, grblHAL, FluidNC, Grbl_ESP32 per USB oder WLAN, Marlin, Ruida (CO₂) und K40. Mehrere Maschinen gleichzeitig, Probefahrt, Auftragsliste und eine Ansicht mit großen Knöpfen für Touch-Bildschirme."),
   ("📷", "Kamera", "USB- oder IP-Kamera: Job beobachten, Zeitraffer aufnehmen und die Zeichnung auf dem Livebild des Werkstücks platzieren."),
   ("📶", "WLAN einrichten", "Maschinen im Netzwerk finden und das WLAN des Boards direkt aus dem Programm einrichten."),
   ("⚙️", "Board-Werkzeuge", "Maschinen-Einstellungen ($$) verständlich erklärt, Firmware flashen (ESP32, Arduino, grblHAL-.zip) und Anschlusspläne mit Jumpern, DIP-Schaltern und externen Treibern."),
   ("♻️", "Platten &amp; Reste", "Ein Zuschnittplan verteilt eine Teileliste auf möglichst wenige Platten. Verbrauchte Flächen werden gemerkt – Teile darauf werden nicht noch einmal geschnitten."),
   ("📖", "Handbuch im Programm", "168 Seiten mit Bildern in 11 Sprachen, mit Suche. Ein „?“ in den Fenstern öffnet die passende Seite."),
   ("🤖", "KI-Zugriff – wenn du willst", "Claude kann im laufenden Programm zeichnen: Formen, Generatoren, Knoten-Abläufe. Nur Entwürfe, nie die Maschine, und aus, bis du ihn einschaltest."),
   ("🔒", "Privat", "Keine Telemetrie, kein Konto, keine Cloud. Deine Zeichnungen bleiben auf deinem Rechner – nur der KI-Zugriff gibt Zeichnungen weiter, wenn du ihn einschaltest."),
   ("🔄", "Updates im Programm", "Ein Klick zum Aktualisieren – unterschriebene Updates direkt von GitHub.")],
  nh="Neu in 0.7", nl='Mit 0.7.4 sagt das Programm, wenn ein Fräser nicht passt: zu dick für ein Loch oder für die Lücken zwischen Zahnrad-Zähnen. Platinen fräsen hat ein eigenes Fenster, lange Rechnungen halten das Programm nicht mehr an, und große Zeichnungen sind viel schneller. Seit 0.7.3 macht der Laser auf Wunsch Teil für Teil fertig, Laser-Ebenen haben Auge, Schloss und Deckkraft, und Rückgängig geht über mehrere Betten. 0.7.2 brachte eine große gemeinsame Sammlung an Umrissen, Mustern und Symbolen für alle Generatoren und 11 Sprachen. 0.7.1 davor brachte 16 neue Generatoren, von Fahrzeugen und Lichterhäusern bis zu Schneidebrett und Spannhilfen, in jedem Generator Karten für eigenen Text, Muster und mehrere Stück, fünf Zeichenwerkzeuge und Zeichen-Ebenen mit eigenen Farben. Es ist eine Beta. Welche Maschinen schon mit CNC Craft laufen, steht unter <a href="machines.html">Getestete Maschinen</a>; das Neue in 0.7 wurde bisher nur am Computer und an simulierten Boards ausprobiert. Bitte zuerst ein kleines Probestück schneiden. Ältere Versionen gibt es unter <a href="' + GH + '/releases">Releases</a>.',
  news=[("new/picker-de.jpg", "91 Generatoren mit Suche und Bildern"), ("new/loco-de.jpg", "Fahrzeuge mit Rädern, die sich drehen"),
        ("new/village-de.jpg", "Lichterhäuser mit Platz für ein Licht"), ("new/arch-de.jpg", "Schwibbögen mit Landschaften hintereinander"),
        ("new/kitlay-de.jpg", "Eine Box im Plan selbst zusammenstellen"), ("new/section-de.jpg", "Schnittansicht: das gefräste Teil aufschneiden")],
  gall="Einige der Generatoren",
  nlink="Alle Änderungen",
  gens=[("boxgen", "Kisten, 35 Arten"), ("cabinet", "Schränke mit Schubladen &amp; Türen"), ("chest", "Schatzkisten"), ("shapebox", "Boxen in jeder Form"),
        ("standee", "Deko-Aufsteller"), ("layerornament", "Schicht-Anhänger"), ("shadowbox", "Schattenboxen"), ("slotornament", "3D-Steckanhänger"),
        ("ornament", "Deko-Anhänger"), ("namegen", "Namen"), ("birth", "Geburtsbuchstaben"), ("family", "Familien-Deko"),
        ("lettertopper", "Buchstaben-Stecker"), ("frame", "Fotorahmen"), ("birdhouse", "Vogelhäuser"),
        ("candyholder", "Pralinen-Halter"), ("foldbox", "Faltschachteln"), ("gear", "Zahnräder &amp; Riemenscheiben"), ("hinge", "Biegescharniere"),
        ("joint", "Holzverbindungen"), ("vent", "Lüftungsgitter"), ("mandala", "Mandalas"), ("puzzle", "Puzzles"), ("scale", "Lineale &amp; Zifferblätter"),
        ("qrcode", "QR-Codes"), ("keychain", "Schlüsselanhänger"), ("label", "Schilder"),
        ("lamp", "Lampen"), ("wallclock", "Wanduhren"), ("phonestand", "Handyhalter"), ("coatrack", "Garderoben"), ("winerack", "Weinregale"), ("moneybox", "Spardosen"),
        ("marblerun", "Kugelbahnen"), ("gameboard", "Spielbretter"), ("dicetower", "Würfeltürme"), ("animals", "Stecktiere"), ("loom", "Webrahmen"), ("laptopstand", "Laptop-Ständer"), ("eggstand", "Eierhalter"), ("adventcal", "Adventskalender"), ("vehicle", "Fahrzeuge"), ("spintop", "Kreisel"), ("fourrow", "Vier in einer Reihe"), ("braingame", "Knobelspiele"), ("villagehouse", "Lichterhäuser"), ("candlearch", "Schwibbögen"), ("mobile", "Mobiles"), ("cutboard", "Schneidebretter"), ("petbowl", "Napfständer"), ("jewelstand", "Schmuckständer"), ("rollholder", "Rollenhalter"), ("cleat", "Werkzeughalter für die Schiene"), ("easel", "Buchständer &amp; Staffeleien"), ("shopgauge", "Werkstatt-Lehren"), ("clampkit", "Spannhilfen"), ("trellis", "Rankhilfen"), ("gardenhouse", "Insektenhotels &amp; Futterhäuser"), ("windspinner", "Windspiele"), ("firebasket", "Feuerkörbe (Plasma)")],
  ch="Für Maker gebaut", cl="CNC Craft vereint, wofür man sonst drei Programme braucht:",
  cmp=["Design", "CAM", "Maschinensteuerung", "CNC Craft"],
  sh="Bilder", sl="Bild anklicken zum Vergrößern. Die Bilder zeigen den aktuellen Entwicklungsstand, direkt aus dem Programm.",
  shotlist=[("01-design-fraese", "Design &amp; CAM", "Zeichnung mit Fräsbahnen"), ("02-simulation", "Simulation", "zusehen, wie das Material weggefräst wird"),
            ("03-laser", "Laser", "Ebenen zum Gravieren und Schneiden"), ("04-plasma", "Plasma", "Schnitte, Einstichpunkte und Anfahrbahnen"),
            ("05-anschluesse", "Anschlussplan", "Jumper für Mikroschritte und zweiten Y-Motor"),
            ("06-mks-max", "MKS DLC32 MAX", "wie das echte Board, Stecker in Original-Farben"),
            ("07-extern", "Externe Treiber", "TB6600 / DM542 anschließen – Maus aufs Kabel hebt es hervor"),
            ("08-bildgravur", "Bildgravur", "Original und Gravur nebeneinander, automatisch verbessern"),
            ("09-materialansicht", "Materialansicht", "so sieht der Job auf Schiefer aus"),
            ("10-formen", "Form-Werkzeuge", "Versatz, Array, Text auf Pfad und mehr in einem Menü"),
            ("11-betten", "Mehrere Betten", "drei Betten in einem Projekt, jedes mit eigener Maschinenart"),
            ("12-entwurf-3d", "Entwurf in 3D", "auf dem Material zeichnen, mit dem Fräsergebnis"),
            ("13-drehbank", "Drehbank", "erste Stufe, noch an keiner echten Drehbank getestet"),
            ("14-knoten", "Knoten-Editor", "wiederverwendbare Abläufe"),
            ("15-kisten-3d", "Kisten in 3D", "eine Schatzkiste mit gebogenem Deckel, per Klick geöffnet"),
            ("16-aufsteller", "Deko-Aufsteller", "14 Anlässe, mit eigenen Namen"),
            ("17-handbuch", "Handbuch", "168 Seiten mit Bildern, im Programm")],
  dh="Download", dlead='Kostenlos für alle. Neueste Version: <b data-version>siehe GitHub</b>. Alle Dateien und ältere Versionen gibt es unter <a href="' + GH + '/releases">GitHub Releases</a>.',
  flatpak="Flatpak – ein Klick, Updates von selbst",
  dcards=[("🍎 macOS", [("mac-arm", "Apple-Chip (M1–M4) · .dmg"), ("mac-intel", "Intel · .dmg")], "Noch nicht von Apple signiert: beim ersten Start meldet macOS „nicht verifiziert“. Dann: Systemeinstellungen → Datenschutz &amp; Sicherheit → „Dennoch öffnen“."),
          ("🪟 Windows", [("win", "Installation · .exe"), ("win-msi", "Installation · .msi")], "Wenn Windows SmartScreen warnt: „Weitere Informationen“ → „Trotzdem ausführen“."),
          ("🐧 Linux", [("appimage", "AppImage"), ("deb", "Debian/Ubuntu · .deb"), ("rpm", "Fedora/openSUSE · .rpm")], "AppImage: ausführbar machen und starten.")],
  safety=("⚠️ Sicherheit zuerst", ["Laser nie unbeaufsichtigt laufen lassen – Laserschutzbrille tragen und Feuerlöscher bereithalten.",
          "Jede Maschine braucht einen echten Not-Aus-Schalter. Die Stopp-Knöpfe im Programm ersetzen ihn nicht.",
          "Neue Jobs zuerst ohne Werkstück oder mit wenig Leistung testen. CNC Craft ist eine Beta-Version ohne Gewährleistung."]),
  fh2="Häufige Fragen",
  faq=[("Ist CNC Craft wirklich kostenlos?", "Ja. CNC Craft ist Open Source unter der Lizenz GPL-3.0. Alle Funktionen sind frei, es gibt keine Bezahl-Version und kein Abo."),
       ("Welche Maschinen und Steuerungen werden unterstützt?", "Laser, CNC-Fräsen und Plasmaschneider mit GRBL, grblHAL, FluidNC oder Grbl_ESP32 (USB und WLAN), Marlin, Ruida-CO₂-Steuerungen und K40-Laser (M2 Nano). Welche Maschinen schon wirklich damit laufen, steht unter <a href=\"machines.html\">Getestete Maschinen</a>. Deine kannst du dort melden."),
       ("Ersetzt es LightBurn oder Estlcam?", "CNC Craft ist eine kostenlose Alternative mit ähnlicher Arbeitsweise: Laser-Ebenen wie in LightBurn, Fräsbahnen wie in Estlcam und Maschinensteuerung wie in OpenBuilds. Es ist mit diesen Produkten nicht verbunden."),
       ("Läuft es auf Mac und Linux?", "Ja – macOS (Apple-Chip und Intel), Windows 10/11 und Linux (AppImage, .deb, .rpm)."),
       ("Benutzt CNC Craft eine KI?", "Nur, wenn du das willst. Es gibt einen Zugriff für Claude, der am Anfang ausgeschaltet ist. Er kann zeichnen und die Generatoren benutzen, aber nie eine Maschine bewegen, verbinden oder starten."),
       ("Wird es noch weiterentwickelt?", "Ja, CNC Craft ist in der Beta-Phase und bekommt regelmäßig neue Funktionen. Fehlermeldungen und Ideen sind auf GitHub willkommen.")],
  suh="CNC Craft unterstützen", sul="CNC Craft ist kostenlos und bleibt es. Wenn es dir hilft, kannst du die Entwicklung unterstützen – oder einfach einen Stern geben und es weitererzählen.",
  kofi="☕ Ko-fi", spons="💜 GitHub Sponsors", issues="🐞 Fehler melden",
  foot=['Gemacht von Andreas Piaszek – <a href="https://www.youtube.com/results?search_query=Andys+3D+World">Andys 3D World</a> auf YouTube, TikTok und Instagram.',
        'Entwickelt mit Hilfe des KI-Werkzeugs <a href="https://claude.com/claude-code">Claude Code</a> von Anthropic; jede Änderung wird geprüft. Was an einer echten Maschine getestet ist und was noch nicht, steht im <a href="' + GH + '/blob/main/CHANGELOG.md">Changelog</a>. <a href="machines.html">Getestete Maschinen</a>.',
        'Freie Software unter der <a href="' + GH + '/blob/main/LICENSE">GNU GPL v3</a>. <a href="{legal}">Datenschutz</a>: kein Tracking und keine Cookies auf dieser Seite.{imprint}',
        'Produktnamen (LightBurn, Estlcam, OpenBuilds, MKS, BIGTREETECH, Sienci, Arduino, Ruida …) gehören ihren Inhabern und beschreiben nur ähnliche Arbeitsweisen und Kompatibilität. CNC Craft ist mit ihnen nicht verbunden und wird von ihnen nicht unterstützt.'],
 ),
}

import re as _re
CSS = _re.sub(r"/\*.*?\*/", "", open(OUT + "/assets/site.css").read(), flags=_re.S)
CSS = _re.sub(r"\s*\n\s*", "", CSS)

def page(lang):
    t = T[lang]; b = t["base"]
    url = SITE + t["path"]
    ld = {"@context": "https://schema.org", "@type": "SoftwareApplication", "name": "CNC Craft",
          "applicationCategory": "DesignApplication", "operatingSystem": "macOS, Windows, Linux",
          "description": t["desc"], "url": url, "downloadUrl": GH + "/releases", "license": "https://www.gnu.org/licenses/gpl-3.0.html",
          "image": SITE + t["ogimg"], "author": {"@type": "Person", "name": "Andreas Piaszek"},
          "offers": {"@type": "Offer", "price": "0", "priceCurrency": "EUR"}}
    faqld = {"@context": "https://schema.org", "@type": "FAQPage", "mainEntity": [
        {"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": a}} for q, a in t["faq"]]}
    nav = t["nav"]
    feats = "\n".join(f'      <div class="card"><div class="ico">{i}</div><h3>{h}</h3><p>{p}</p></div>' for i, h, p in t["feats"])
    cmp = t["cmp"]
    compare = f'<span class="box">{cmp[0]}</span><span class="op">+</span><span class="box">{cmp[1]}</span><span class="op">+</span><span class="box">{cmp[2]}</span><span class="op">=</span><span class="box res">{cmp[3]}</span>'
    def pic(f, alt, sizes, extra=""):
        d = f'{b}assets/img/{t["shots"]}'
        return (f'<img src="{d}/{f}-960.webp" srcset="{d}/{f}-480.webp 480w, {d}/{f}-960.webp 960w, {d}/{f}-1800.webp 1800w" sizes="{sizes}" '
                f'data-full="{d}/{f}-1800.webp" alt="{alt}" width="1800" height="1125"{extra}>')
    lazy = ' loading="lazy" decoding="async"'
    shots = "\n".join("      <figure>" + pic(f, f"CNC Craft – {h}: {c}", "(max-width: 700px) calc(100vw - 32px), 540px", lazy) + f"<figcaption><b>{h}</b> – {c}</figcaption></figure>"
                      for f, h, c in t["shotlist"][1:])
    dcards = "\n".join(
        f'      <div class="card"><h3>{h}</h3>' + (FLATPAK.format(t["flatpak"]) if "Linux" in h else "") + "".join(f'<a data-asset="{k}" href="{REL}">⬇ {lab}</a>' for k, lab in links) + f'<div class="hint">{hint}</div></div>'
        for h, links, hint in t["dcards"])
    faq = "\n".join(f'      <details class="card"><summary><b>{q}</b></summary><p style="margin-top:8px">{a}</p></details>' for q, a in t["faq"])
    safety = "".join(f"<li>{x}</li>" for x in t["safety"][1])
    legal = LEGAL[lang]["privacy"][0]
    imp = f' · <a href="{LEGAL[lang]["imprint"][0]}">{LEGAL[lang]["imprint"][1]}</a>' if CONTACT["address"] else ""
    foot = "\n".join(f"    <p>{x}</p>".replace("{legal}", legal).replace("{imprint}", imp) for x in t["foot"])
    gens = "\n".join(f'      <figure class="card"><img src="{b}assets/img/gen/{k}.webp" alt="CNC Craft – {h}" width="640" height="420" loading="lazy" decoding="async"><figcaption>{h}</figcaption></figure>' for k, h in t["gens"])
    news = "\n".join(f'      <figure class="card"><img src="{b}assets/img/{f}" alt="CNC Craft – {h}" width="640" height="420" loading="lazy" decoding="async"><figcaption>{h}</figcaption></figure>' for f, h in t["news"])
    chips = "".join(f'<span class="chip">{c}</span>' for c in t["chips"])
    first = t["shotlist"][0]
    return f'''<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="google-site-verification" content="izVhnJmeq4e1aORJ0nFrQnx2Yg6ycCgWRUR2bTXYxkI">
<title>{t["title"]}</title>
<meta name="description" content="{t["desc"]}">
<link rel="canonical" href="{url}">
<link rel="alternate" hreflang="en" href="{SITE}">
<link rel="alternate" hreflang="de" href="{SITE}de/">
<link rel="alternate" hreflang="x-default" href="{SITE}">
<link rel="icon" type="image/png" href="{b}assets/favicon.png">
<meta name="theme-color" content="#111019">
<meta property="og:type" content="website">
<meta property="og:site_name" content="CNC Craft">
<meta property="og:title" content="{t["title"]}">
<meta property="og:description" content="{t["desc"]}">
<meta property="og:url" content="{url}">
<meta property="og:image" content="{SITE}{t["ogimg"]}">
<meta property="og:image:width" content="1280">
<meta property="og:image:height" content="640">
<meta name="twitter:card" content="summary_large_image">
<style>{CSS}</style>
<script type="application/ld+json">{json.dumps(ld, ensure_ascii=False)}</script>
<script type="application/ld+json">{json.dumps(faqld, ensure_ascii=False)}</script>
</head>
<body>
<header class="top">
  <div class="wrap">
    <a class="brand" href="./"><img src="{b}assets/icon-68.webp" alt="" width="34" height="34">CNC <b>Craft</b></a>
    <nav class="nav">
      <a class="hide-sm" href="#features">{nav[0]}</a>
      <a class="hide-sm" href="#screenshots">{nav[1]}</a>
      <a href="#download">{nav[2]}</a>
      <a class="hide-sm" href="#faq">{nav[3]}</a>
      <a class="hide-sm" href="{GH}">GitHub</a>
      <a class="lang" href="{t["langlink"][0]}" hreflang="{"de" if lang == "en" else "en"}">{t["langlink"][1]}</a>
    </nav>
  </div>
</header>

<main>
<div class="hero">
  <div class="wrap">
    {greeting.html(lang, b)}
    <h1>{t["h1"]}</h1>
    <p class="sub">{t["sub"]}</p>
    <div class="chips">{chips}</div>
    <div class="cta">
      <a id="dl-main" class="btn primary" href="#download" data-mac="{t["dlmac"]}" data-win="{t["dlwin"]}" data-linux="{t["dllinux"]}">⬇ <span>{t["dl"]}</span></a>
      <a class="btn" href="{GH}">{t["gh"]}</a>
    </div>
    <div class="dl-note">{t["note"]} <span data-version>0.7.4</span> <span id="dl-os-note" data-mac="{t["notemac"]}" data-win="{t["notewin"]}" data-linux="{t["notelinux"]}"></span></div>
    {pic(first[0], t["heroalt"], "(max-width: 1072px) calc(100vw - 32px), 1040px", ' class="hero-shot" fetchpriority="high"')}
  </div>
</div>

<section id="features">
  <div class="wrap">
    <h2>{t["fh"]}</h2>
    <p class="lead">{t["fl"]}</p>
    <div class="grid">
{feats}
    </div>
  </div>
</section>

<section id="new" class="alt">
  <div class="wrap">
    <h2>{t["nh"]}</h2>
    <p class="lead">{t["nl"]} <a href="{GH}/blob/main/CHANGELOG.md">{t["nlink"]} →</a></p>
    <div class="grid news">
{news}
    </div>
    <h3 class="gall">{t["gall"]}</h3>
    <div class="grid gens">
{gens}
    </div>
  </div>
</section>

<section>
  <div class="wrap">
    <h2>{t["ch"]}</h2>
    <p class="lead">{t["cl"]}</p>
    <div class="compare">{compare}</div>
  </div>
</section>

<section id="screenshots">
  <div class="wrap">
    <h2>{t["sh"]}</h2>
    <p class="lead">{t["sl"]}</p>
    <div class="shots">
{shots}
    </div>
  </div>
</section>

<section id="download" class="alt">
  <div class="wrap">
    <h2>{t["dh"]}</h2>
    <p class="lead">{t["dlead"]}</p>
    <div class="dl-grid">
{dcards}
    </div>
    <div class="warn" style="margin-top:28px">
      <h3>{t["safety"][0]}</h3>
      <ul>{safety}</ul>
    </div>
  </div>
</section>

<section id="faq">
  <div class="wrap">
    <h2>{t["fh2"]}</h2>
    <div class="grid" style="grid-template-columns:1fr">
{faq}
    </div>
  </div>
</section>

<section class="alt">
  <div class="wrap">
    <h2>{t["suh"]}</h2>
    <p class="lead">{t["sul"]}</p>
    <div class="cta" style="justify-content:flex-start">
      <a class="btn" href="https://ko-fi.com/andys3dworld">{t["kofi"]}</a>
      <a class="btn" href="https://github.com/sponsors/Andys-3D-World">{t["spons"]}</a>
      <a class="btn" href="{GH}">{t["gh"]}</a>
      <a class="btn" href="{GH}/issues">{t["issues"]}</a>
    </div>
  </div>
</section>
</main>

<footer>
  <div class="wrap">
{foot}
  </div>
</footer>
<script src="{b}assets/site.js"></script>
</body>
</html>
'''

# Privacy policy and imprint of this website (the app has its own PRIVACY.md).
# The imprint page is only written once CONTACT["address"] is filled in (German law: § 5 DDG).
CONTACT = dict(
    name="Andreas Piaszek",
    address="",   # street, postcode, town – one line per entry separated by "<br>"
    email="",     # e-mail address for the imprint and privacy policy
)
LEGAL = {
 "en": dict(privacy=("privacy.html", "Privacy policy"), imprint=("imprint.html", "Imprint"), back="← Back to CNC Craft",
  body=lambda c: f'''
<h2>Who is responsible</h2>
<p>{c}</p>
<h2>Hosting</h2>
<p>This website is hosted by GitHub Pages (GitHub Inc., 88 Colin P. Kelly Jr. St, San Francisco, CA 94107, USA).
When you open a page, GitHub processes the usual connection data (IP address, time, requested page, browser) to deliver
the page and to keep the service secure. GitHub may process this data in the USA. Legal basis: Art. 6 (1) (f) GDPR
(legitimate interest in a reliable website). Details:
<a href="https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement">GitHub Privacy Statement</a>.</p>
<h2>Latest version</h2>
<p>To show the current version and the right download links, the page asks the public GitHub API
(<code>api.github.com</code>) for the latest release. Your browser connects to GitHub for this; no other data is sent.</p>
<h2>No cookies, no tracking</h2>
<p>This website sets no cookies and uses no analytics, no tracking and no embedded third-party content.
Fonts, images and videos are served from this website itself.</p>
<h2>Links</h2>
<p>Links to GitHub, Ko-fi, GitHub Sponsors and YouTube only take effect when you click them. From then on, the privacy
policy of that website applies.</p>
<h2>The app</h2>
<p>What the CNC Craft program itself does (and does not) send is described in
<a href="{GH}/blob/main/PRIVACY.md">PRIVACY.md</a>.</p>
<h2>Your rights</h2>
<p>You have the right to information, correction, deletion and restriction of processing, to object and to data
portability, and to complain to a data protection supervisory authority. This website itself stores no personal
data; for data processed by GitHub, please contact GitHub.</p>'''),
 "de": dict(privacy=("datenschutz.html", "Datenschutzerklärung"), imprint=("impressum.html", "Impressum"), back="← Zurück zu CNC Craft",
  body=lambda c: f'''
<h2>Verantwortlich</h2>
<p>{c}</p>
<h2>Hosting</h2>
<p>Diese Webseite liegt bei GitHub Pages (GitHub Inc., 88 Colin P. Kelly Jr. St, San Francisco, CA 94107, USA).
Beim Aufruf einer Seite verarbeitet GitHub die üblichen Verbindungsdaten (IP-Adresse, Uhrzeit, aufgerufene Seite,
Browser), um die Seite auszuliefern und den Dienst abzusichern. GitHub kann diese Daten in den USA verarbeiten.
Rechtsgrundlage: Art. 6 Abs. 1 lit. f DSGVO (berechtigtes Interesse an einer zuverlässigen Webseite). Mehr dazu:
<a href="https://docs.github.com/de/site-policy/privacy-policies/github-general-privacy-statement">Datenschutzerklärung von GitHub</a>.</p>
<h2>Aktuelle Version</h2>
<p>Damit die aktuelle Version und die passenden Download-Links angezeigt werden, fragt die Seite die öffentliche
GitHub-Schnittstelle (<code>api.github.com</code>) nach dem neuesten Release. Dein Browser verbindet sich dafür mit
GitHub; weitere Daten werden nicht gesendet.</p>
<h2>Keine Cookies, kein Tracking</h2>
<p>Diese Webseite setzt keine Cookies und nutzt keine Statistik, kein Tracking und keine eingebetteten Inhalte
anderer Anbieter. Schriften, Bilder und Videos kommen von dieser Webseite selbst.</p>
<h2>Links</h2>
<p>Links zu GitHub, Ko-fi, GitHub Sponsors und YouTube wirken erst, wenn du sie anklickst. Ab dann gilt die
Datenschutzerklärung der jeweiligen Seite.</p>
<h2>Das Programm</h2>
<p>Was das Programm CNC Craft selbst sendet (und was nicht), steht in
<a href="{GH}/blob/main/PRIVACY.md">PRIVACY.md</a>.</p>
<h2>Deine Rechte</h2>
<p>Du hast das Recht auf Auskunft, Berichtigung, Löschung und Einschränkung der Verarbeitung, auf Widerspruch und
Datenübertragbarkeit sowie auf Beschwerde bei einer Datenschutz-Aufsichtsbehörde. Diese Webseite selbst speichert
keine personenbezogenen Daten; für die bei GitHub verarbeiteten Daten wende dich bitte an GitHub.</p>'''),
}


def contact_html(with_address):
    parts = [CONTACT["name"]]
    if with_address and CONTACT["address"]:
        parts.append(CONTACT["address"])
    if CONTACT["email"]:
        parts.append(f'<a href="mailto:{CONTACT["email"]}">{CONTACT["email"]}</a>')
    else:
        parts.append(f'<a href="{GH}/issues">{GH}/issues</a>')
    return "<br>".join(parts)


def legal_page(lang, kind):
    t, L = T[lang], LEGAL[lang]
    b = t["base"]
    title = L[kind][1]
    if kind == "privacy":
        body = L["body"](contact_html(True))
    else:
        body = f'<h2>{"Angaben gemäß § 5 DDG" if lang == "de" else "Information according to § 5 DDG (German law)"}</h2><p>{contact_html(True)}</p>'
    return f'''<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} – CNC Craft</title>
<meta name="robots" content="noindex">
<link rel="icon" type="image/png" href="{b}assets/favicon.png">
<style>{CSS}</style>
</head>
<body>
<header class="top">
  <div class="wrap">
    <a class="brand" href="./"><img src="{b}assets/icon-68.webp" alt="" width="34" height="34">CNC <b>Craft</b></a>
  </div>
</header>
<main>
<section>
  <div class="wrap" style="max-width:760px">
    <h1 style="font-size:2rem">{title}</h1>
{body}
    <p style="margin-top:28px"><a href="./">{L["back"]}</a></p>
  </div>
</section>
</main>
</body>
</html>
'''


os.makedirs(OUT + "/de", exist_ok=True)
greeting.write_motifs(OUT)
for lang, folder in (("en", OUT), ("de", OUT + "/de")):
    open(folder + "/" + LEGAL[lang]["privacy"][0], "w").write(legal_page(lang, "privacy"))
    if CONTACT["address"]:
        open(folder + "/" + LEGAL[lang]["imprint"][0], "w").write(legal_page(lang, "imprint"))
    else:
        print(f"imprint ({lang}) not written – fill in CONTACT['address'] in tools/website/build.py")
for lang, folder in (("en", OUT), ("de", OUT + "/de")):
    text = machines.page(lang, T[lang]["base"], CSS, SITE, GH, SOON[lang])
    open(folder + "/" + machines.TEXT[lang]["file"], "w").write(text)
open(OUT + "/index.html", "w").write(page("en"))
open(OUT + "/de/index.html", "w").write(page("de"))
import datetime
TODAY = datetime.date.today().isoformat()
open(OUT + "/sitemap.xml", "w").write(f'''<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">
  <url><loc>{SITE}</loc><lastmod>{TODAY}</lastmod><xhtml:link rel="alternate" hreflang="de" href="{SITE}de/"/><xhtml:link rel="alternate" hreflang="en" href="{SITE}"/></url>
  <url><loc>{SITE}de/</loc><lastmod>{TODAY}</lastmod><xhtml:link rel="alternate" hreflang="de" href="{SITE}de/"/><xhtml:link rel="alternate" hreflang="en" href="{SITE}"/></url>
  <url><loc>{SITE}machines.html</loc><lastmod>{TODAY}</lastmod><xhtml:link rel="alternate" hreflang="de" href="{SITE}de/machines.html"/><xhtml:link rel="alternate" hreflang="en" href="{SITE}machines.html"/></url>
  <url><loc>{SITE}de/machines.html</loc><lastmod>{TODAY}</lastmod><xhtml:link rel="alternate" hreflang="de" href="{SITE}de/machines.html"/><xhtml:link rel="alternate" hreflang="en" href="{SITE}machines.html"/></url>
</urlset>
''')
print("ok")
