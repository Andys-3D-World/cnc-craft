# CNC Craft

🇬🇧 [English](README.md) · 🇩🇪 **Deutsch** · 🌐 **Webseite: [andys-3d-world.github.io/cnc-craft/de](https://andys-3d-world.github.io/cnc-craft/de/)** <img src="https://andys-3d-world.github.io/cnc-craft/assets/greeting/readme-de.svg" alt="">

Open-Source-Programm für **Laser, CNC-Fräse und Plasma** (auch für Schneide- und Stiftplotter und, als erste Stufe, für
die Drehbank) – Design, CAM und Maschinensteuerung in einem, kein Wechseln mehr zwischen drei Programmen.
Läuft auf macOS, Windows und Linux. In Rust geschrieben, gezeichnet von der Grafikkarte, ohne Web-Ansicht.

**Status: 0.7.4 Beta** – seit 0.6.0 ein eigenes Programm ohne Web-Ansicht. Bitte testen, Fehler melden, und Maschinen zuerst ohne Werkstück / mit wenig Leistung ausprobieren.

![CNC Craft – Zeichnen und Fräsbahnen](docs/screenshots/01-design-fraese.png)

## Was es kann

**Zeichnen & Import**
- Zeichenwerkzeuge mit Bézier-Kurven und Knotenbearbeitung, Text mit 110+ Schriften, Einlinien-Schriften und allen
  Systemschriften, Maße und Bedingungen, Verschmelzen und Ritzen, Muster, Vervielfältigen / „Bett füllen“,
  verknüpfte Kopien, die dem Original folgen, Verschachteln (auch in Reststücke)
- Wie im CAD-Programm: genaue Maße beim Zeichnen eintippen, Befehlszeile, Fangpunkte, Skizzen-Bedingungen, Verbinden,
  Strecken, Ecken- und Versatz-Werkzeuge
- Formen-Bibliothek, QR-Codes, Strichcodes, Seriennummern und variabler Text
- Mehrere Projekte gleichzeitig offen und mehrere Betten pro Projekt (wie Druckplatten im Slicer), jedes mit eigener Maschinenart
- **91 Generatoren** in einem Fenster mit Suche und Bildern: Boxen mit Fingerzinken (35 Arten – auch im Plan selbst zusammengestellt, vom Schrank mit Schubladen und Türen bis zu Schatzkiste,
  Sichtlagerkasten, Elektronik-Gehäuse und Flaschenträger), Puzzles, Deko-Aufsteller für 14 Anlässe mit eigenen Namen, Schicht-Anhänger,
  Deko-Anhänger für jede Jahreszeit
  (Weihnachten, Ostern, Halloween, Frühling, Sommer, Herbst, Liebe – auch zweilagig mit Landschaft),
  3D-Steckanhänger, Wort-Kachel-Anhänger, Schattenboxen / Lichterbögen mit LED-Ausschnitten und Ständer, Buchstaben-Topper,
  Geburtsbuchstaben (Name, Datum und Geburtsdaten mit eigenen Bildern), Vogelhäuser, Mandalas, Namen aus einem Stück
  mit Symbolen, Zahnräder (Stirnräder, Zahnstangen, Riemenscheiben, Kettenräder – mit Bohrung und Passfedernut),
  Flex-Scharniere, Lineale und Zifferblätter, Holzverbindungen (Fingerzinken, Schwalbenschwanz), Steckregale, Lamellen-Wände,
  Lüftungsgitter, Schilder, Schlüsselanhänger und dreilagige Bilderrahmen für jede Jahreszeit; Dinge zum Zusammenstecken für zu
  Hause wie Lampen, Handy-, Laptop- und Kopfhörerhalter, Buchständer, Schmuckständer, Eierhalter, Schneidebretter, Garderoben, Weinregale, Tabletts, Uhren, Spardosen, Blumenständer und ein Hocker;
  Spielbretter, Knobelspiele, Kreisel, Kugelbahn, Stecktiere, Fahrzeuge, Webrahmen und Würfelturm; Lichterhäuser, Schwibbögen,
  Mobiles und Adventskalender; Werkstatt-Lehren und Spannhilfen; Gartenhäuser, Windspiele, Schilder, Zaunfüllungen und ein Feuerkorb für Plasma; Rohre
  passend schneiden, Flügelrippen, Wortbilder, LED-Schilder und mehr – alle mit 3D-Ansicht in echten Materialien, Deckel, Türen
  und Schubladen gehen per Klick auf, dazu Karten für eigenen Text, Muster und mehrere Stück
- **Teile und eigene Generatoren:** Lochkreis, Frontplatte, Riemenform, Speichenrad, Rohrschelle, Bogenfenster und mehr
  mit Reglern – jedes ist eine kurze Vorlage, die du ändern, speichern und als Datei weitergeben kannst
- Schrift und Logos biegen: Kreisbogen, Wölbung, Welle, Keil, Lupe, Strudel, in eine Form oder an eine Linie – später wieder änderbar
- In jedem Zahlenfeld rechnen (`100/3`) und Maßen einen Namen geben
- 3D-Modelle: reparieren, durchschneiden, Körper verbinden oder abziehen, oder daraus Steck-Rippen, gestapelte
  Schichten, Wandbilder oder Faltnetze machen
- Import von SVG, DXF, PDF, EPS, PLT, LightBurn-Projekten (.lbrn2) und Bildern (freistellen, Umriss, Mittellinie oder jede Farbe als eigene Form
  nachzeichnen, Foto als Linien), 3D-Modelle als STL, 3MF, OBJ, PLY, GLB und STEP, G-Code zurück in Formen –
  große Dateien werden im Hintergrund gelesen; geänderte Zeichnung neu einlesen, alle Einstellungen der Formen bleiben
- Großes Teil in Stücke mit Fugen teilen (Puzzle, Finger oder stumpf) – Fräse, Laser und Plasma
- Lange Platten in Abschnitten fräsen und an Passstiften weiterschieben (Fräse)
- Rohteil mit eigenen Maßen und feste Spannplätze (Schraubstock, Anschlag): Nullpunkt mit einem Klick, ohne Fahrt
- Entwurf auch in 3D, mit dem Fräsergebnis unter der Zeichnung; einfache 3D-Körper aus der Zeichnung (Extrudieren)
- Werkzeugmagazin mit Plätzen (automatisch noch ungetestet)
- Zuschnittplan: eine Teileliste auf möglichst wenige Platten verteilen, mit Maserung, Kantenband und Resten
- Drehbank (erste Stufe, noch an keiner echten Drehbank getestet): Planen, Schruppen, Schlichten, Einstiche, Bohren, Ausdrehen, Gewinde, Abstechen
- 3D-Ansicht der fertigen Teile, Node-Graph für wiederverwendbare Abläufe
- KI-Zugriff (ab Werk aus): Claude kann im laufenden Programm zeichnen, Generatoren und den Knoten-Editor benutzen (über MCP) –
  nur Entwürfe, nie die Maschine. Schalter und Anleitung: Einrichten → Programm

**Fräse (CAM)**
- Werkzeug-Bibliothek wie in Estlcam (Schaft-, Kugel-, V-, Fasen-, Abrundfräser, Bohrer, Gewindefräser …), nach Material sortiert,
  mit einem Fenster für gängige Fräser mit Startwerten, Import von
  Werkzeugen aus Fusion 360, VCarve und Aspire, Material-Datenbank mit Schnittdaten, Verschleiß-Ausgleich, Beschichtung
- Außen / Innen / Auf der Linie, Taschen, adaptives Räumen, Schlichtgang, Rampe, Haltestege, Zwiebelhaut, Dogbones, Bohren, Stufenbohrung, Fasen, runde Kanten,
  Planfräsen und Opferplatte planen, V-Carve & Inlay, Foto mit V-Stichel, Flöten, Flächenmuster, T-Nuten und Schlüssellöcher, erhabene Schrift, Profilleisten, trochoidale Konturen, Restmaterial, Gewindefräsen (innen/außen), mehrere
  Bearbeitungen pro Form
- Zweiseitig fräsen: Vorderseite, Werkstück auf Passstiften wenden, Rückseite (2,5D und 3D-Modelle)
- G-Code-Dateien für GRBL, LinuxCNC, Mach3 und Mach4, in Millimeter oder Zoll; eigene G-Code-Zeilen am Anfang, dazwischen und am Ende
- Platinen aus Gerber- und Bohrdateien: Isolationsbahnen oder das ganze überflüssige Kupfer, Löcher, Kontur, beide Seiten mit Passstiften, Lötstopp und Beschriftung
- Sagt vor dem Start, wenn ein Fräser zu dick für ein Loch ist oder nicht in Lücken kommt, und nennt einen passenden
- 3D-Fräsen aus 3D-Modellen und Reliefs aus Bildern oder Text (Schruppen und Schlichten, ganz oder nur gewählte Flächen), automatisch in Ausschnitte, Löcher und Taschen zerlegen,
  Rohteil beidseitig planen
- **Drehachse beim Fräsen** (entlang X oder Y): Gravieren, Konturen, Taschen, V-Carve und Bohren auf runden Teilen;
  3D-Modelle rundherum (4. Achse simultan) oder von mehreren Seiten (Indexieren), gedrehte Stäbe, Vierkant rund fräsen;
  Vierkant- und Rechteckrohre mit Schnitten um die Ecken (ab Werk aus, noch an keiner echten Maschine getestet)
- Werkzeugwechsel mit Längenmessung, Nachmessen bei langen Jobs, Antasten in Z und X/Y (Ecke, Kante, Mitte), schief liegende Platten (der Job dreht sich mit), Höhenkarte, Bohrzyklen G81–G89 auf GRBL,
  langsamer in engen Kurven

**Laser**
- Ebenen wie in LightBurn (Füllen, Linie, Schneiden, Füllen + Linie) mit Schnittreihenfolge, Freischnitt, Schnittbreiten-Ausgleich und Haltestegen;
  jede Ebene lässt sich abschalten
- Jede Ebene lässt sich beim Zeichnen ausblenden, sperren oder abblenden; auf Wunsch wird jedes Teil ganz fertig
  graviert und ausgeschnitten, bevor das nächste beginnt
- Rahmen mit schwachem Laserlicht, solange du den Knopf hältst; gewölbte Teile, bei denen der Kopf der Wölbung in Z folgt
- Bildgravur mit 14 Arten, Gradationskurve, automatischem Verbessern und Vorher/Nachher-Vorschau – auf der Grafikkarte
  nachbearbeitet
- Materialansicht mit 29 Materialien (Holz, Sperrholz, MDF, Acryl, Gravurlaminat, Alu roh und eloxiert, Messing,
  Stahl, Edelstahl, Schiefer …), Materialvorlagen inkl. Faserlaser, Testraster,
  eigene Vorlagen, weniger Leistung in Ecken für Laser ohne M4
- Rotationsachse für Becher und Flaschen, Kamera-Ausrichtung und Materialerkennung

**Plasma**
- Schnittspalt-Ausgleich, Anfahrbahnen, Einstichpunkte, Materialvorlagen (40 A / 60 A Luftplasma), Blechhöhe
  abtasten, Höhenregelung (THC), Ausfahrbahnen, Wärme verteilen, Einstichzähler, schiefe Platten ausrichten
- Testschnitte, langsamer in Ecken, kleine Löcher, Start am Plattenrand, mitten im Schnitt fortsetzen, Höhenkarte für welliges Blech,
  Restgitter zerteilen
- Kürzeste Schnittreihenfolge, Eilfahrten umfahren fertige Teile, Restplatten-Verwaltung (verbrauchte Fläche wird
  nicht nochmal geschnitten)

**Plotter**
- Schneideplotter mit Schleppmesser (Versatz und Eindrehen an Ecken werden gerechnet) und Stiftplotter, über HPGL oder G-Code

**Simulation**
- 3D-Simulation auf der Grafikkarte – flüssig auch mit Millionen Bewegungen – mit Zeit, Weg und Kostenrechner
- **Materialabtrag live:** sehen, wie das Material weggefräst wird – mit Fräser, Spannmutter und Spindel –,
  Brandspuren und Schnitte vom Laser, Schnittspalt vom Plasma; auch auf der Drehachse, wo sich das Teil dreht;
  läuft auch live beim echten Job mit
- Kollisions-Warnungen: Eilgang ins Material, Schaft oder Spannmutter am Material – mit G-Code-Zeile
- Schnittansicht: das gefräste Teil an jeder Stelle aufschneiden
- G-Code-Editor (auch während der Job läuft), Bahn anklicken springt zur Zeile, Job ab beliebiger Zeile oder ab einem Werkzeugwechsel fortsetzen
- Verbindung, manuelle Fahrt, Status und Position auf derselben Seite

**Maschinensteuerung**
- GRBL / grblHAL / FluidNC / Grbl_ESP32 (USB und WLAN), Marlin, Ruida (CO₂), K40 (M2 Nano)
- Mehrere Maschinen gleichzeitig (z. B. Laser per USB und Fräse per WLAN), Jobs laufen im Hintergrund weiter,
  „Alle stoppen“ für alle
- Verfahren nur innerhalb des Betts, Spindel, Laser-Testschuss, Overrides 10–200 %, Eingangs-Lämpchen für
  Endschalter und Taster
- Frequenzumrichter (VFD) über Modbus RTU/TCP, smarte Werkstatt (Absaugung, Kompressor … schalten mit dem Job),
  der Computer bleibt während des Jobs wach
- Kamera (USB-Webcam oder IP-Kamera): zuschauen, Foto/Video, Kamerabild unter der Zeichnung
- Makros, die rechnen und nach dem Verbinden, der Referenzfahrt oder einem fertigen Job angeboten werden;
  überwachter Ordner für G-Code aus anderen Programmen; Fahren mit Knöpfen, Gamepad oder Tastatur, auch Achsen A–C
- Probefahrt ohne Werkzeug, Auftragsliste, Spindel warmlaufen lassen, Wartung und Laufzeiten, Zeitraffer mit der Kamera
- Ansicht mit großen Knöpfen für Touch-Bildschirme; Handy-Ansicht im Heimnetz (Position, Fortschritt, Pause, Stopp) – ab Werk aus, mit Code geschützt

**Einrichtungshilfe**
- Netzwerk-Suche für Maschinen im WLAN/LAN, WLAN einrichten direkt aus der App (auch über das WLAN des Boards)
- Maschinen-Einstellungen ($$) verständlich erklärt, mit Sichern/Laden und Werkseinstellung
- Board flashen (ESP32/ESP32-S3 inkl. grblHAL-Web-Builder-.zip, Arduino UNO/Nano mit GRBL 1.1h)
- **Anschlusspläne für 18 Boards** – Arduino CNC Shield V3, Nano + CNC Shield V4, MKS DLC32 V2.1 und MAX,
  PiBot V4.96 Pro und V5.88 Ultra, 6 Pack und 6 Pack Integrated, Jackpot und Jackpot3, BTT SKR Pro und Rodent,
  OpenBuilds BlackBox 4X und X32, Sienci SuperLongBoard, Arduino Mega + RAMPS, Ruida RDC6445G und RDC6442G –
  wie die echten Boards gezeichnet, mit externen Treibern,
  induktiven NPN/PNP-Sensoren, Drehachse, Displays und Frequenzumrichter

**Und sonst**
- Handbuch im Programm (F1): 168 Seiten mit Bildern in 11 Sprachen, mit Suche; ein „?“ in den Fenstern öffnet die
  passende Seite
- Nachfragen vor dem Schließen, automatisches Sichern und Wiederherstellen nach Absturz, Fehler direkt aus dem
  Programm melden
- Bibliotheken für Werkzeuge, Laser-Ebenen und Plasma-Schnitte mit Export/Import, Komplett-Sicherung und
  Werkstatt-Sync zwischen zwei Computern
- Alle Einstellungen werden zusätzlich als Datei gesichert und überstehen Updates; Update direkt aus der App (signiert)
- 11 Sprachen: Deutsch, English, 简体中文, Français, Español, Italiano, Nederlands, Polski, Português (Brasil), Čeština, Türkçe
- Millimeter oder Zoll für alles, was du siehst und eintippst (Projektdateien bleiben in Millimetern; gespeicherte G-Code-Dateien gehen auch in Zoll)
- Dunkler und heller Modus (☀️ / 🌙 oben rechts), gleiches Aussehen auf macOS, Windows und Linux, Größe der Bedienung passend zum Bildschirm

## Installieren

Die Datei für dein System gibt es beim [neuesten Release](https://github.com/Andys-3D-World/cnc-craft/releases/latest).

- **macOS:** `.dmg` öffnen und CNC Craft in *Programme* ziehen. Beim ersten Start meldet macOS „nicht verifiziert“:
  Systemeinstellungen → Datenschutz & Sicherheit → „Dennoch öffnen“.
- **Windows:** `…_x64-setup.exe` ausführen (SmartScreen: „Weitere Informationen“ → „Trotzdem ausführen“).
- **Linux:** siehe unten.

### Linux

**AppImage (jede Distribution, empfohlen):** eine einzige Datei, aktualisiert sich selbst aus dem Programm
(ⓘ → „Jetzt aktualisieren“). Terminal öffnen (`Strg + Alt + T`) und diese Zeilen ausführen – sie holen die Datei
aus *Downloads*, tragen CNC Craft ins Programm-Menü ein und geben ihm ein Symbol:

```bash
mkdir -p ~/Applications ~/.local/share/applications ~/.local/share/icons ~/.local/share/mime/packages
mv ~/Downloads/CNC.Craft_*_amd64.AppImage ~/Applications/CNC-Craft.AppImage
chmod +x ~/Applications/CNC-Craft.AppImage
curl -L -o ~/.local/share/icons/cnc-craft.png https://raw.githubusercontent.com/Andys-3D-World/cnc-craft/main/native/icons/128x128.png
cat > ~/.local/share/applications/cnc-craft.desktop <<EOT
[Desktop Entry]
Type=Application
Name=CNC Craft
Comment=Laser, CNC-Fräse und Plasma – Design, CAM und Maschinensteuerung
Exec=$HOME/Applications/CNC-Craft.AppImage %f
MimeType=application/x-cnc-craft-project;
Icon=$HOME/.local/share/icons/cnc-craft.png
Categories=Graphics;Engineering;
Terminal=false
EOT
curl -L -o ~/.local/share/mime/packages/cnc-craft.xml https://raw.githubusercontent.com/Andys-3D-World/cnc-craft/main/native/linux/cnc-craft-mime.xml
update-mime-database ~/.local/share/mime; update-desktop-database ~/.local/share/applications
```

Jetzt steht CNC Craft im Programm-Menü (KDE, GNOME …), und ein Doppelklick öffnet `.cncc`-Projekte. Startet die AppImage nicht, FUSE 2 installieren
(Debian/Ubuntu: `sudo apt install libfuse2`, Arch/CachyOS: `sudo pacman -S fuse2`).
Entfernen: `~/Applications/CNC-Craft.AppImage` und `~/.local/share/applications/cnc-craft.desktop` löschen.

**Flatpak (ein Klick, Updates von selbst):** <https://andys-3d-world.github.io/cnc-craft/flatpak/cnc-craft.flatpakref> mit der Software-App öffnen, oder im Terminal:
`flatpak install --user https://andys-3d-world.github.io/cnc-craft/flatpak/cnc-craft.flatpakref`
Auch hier braucht die USB-Verbindung die Gruppe „dialout“ / „uucp“ (siehe unten).

**Debian / Ubuntu / Mint (.deb):** `sudo apt install ~/Downloads/CNC.Craft_*_amd64.deb`
**Fedora (.rpm):** `sudo dnf install ~/Downloads/CNC.Craft-*.x86_64.rpm` · **openSUSE:** `sudo zypper install ~/Downloads/CNC.Craft-*.x86_64.rpm`
Für eine neue Version die neue Datei laden und genauso installieren.

**USB-Verbindung (serieller Port):** dein Benutzer muss serielle Ports benutzen dürfen – einmal ausführen,
danach ab- und wieder anmelden:

```bash
sudo usermod -aG dialout $USER     # Debian, Ubuntu, Mint, Fedora
sudo usermod -aG uucp $USER        # Arch, CachyOS, Manjaro
```

## Bilder

| | |
|---|---|
| ![3D-Simulation](docs/screenshots/02-simulation.png) <br> **Simulation** – zusehen, wie das Material weggefräst wird, mit Zeit und G-Code | ![Laser](docs/screenshots/03-laser.png) <br> **Laser** – Ebenen: Gravieren (Fläche) und Schneiden |
| ![Plasma](docs/screenshots/04-plasma.png) <br> **Plasma** – Schnitte, Einstichpunkte und Anfahrbahnen | ![Anschlussplan](docs/screenshots/05-anschluesse.png) <br> **Anschlussplan** – Jumper für Mikroschritte und zweiten Y-Motor |
| ![MKS DLC32 MAX](docs/screenshots/06-mks-max.png) <br> **MKS DLC32 MAX** – wie das echte Board | ![Externe Treiber](docs/screenshots/07-extern.png) <br> **Externe Treiber** – TB6600 / DM542, Maus aufs Kabel hebt es hervor |
| ![Bildgravur](docs/screenshots/08-bildgravur.png) <br> **Bildgravur** – Fotos mit Vorher/Nachher-Vorschau | ![Materialansicht](docs/screenshots/09-materialansicht.png) <br> **Materialansicht** – Ergebnis auf Holz, Schiefer oder Acryl |
| ![Formen-Werkzeuge](docs/screenshots/10-formen.png) <br> **Formen-Werkzeuge** – Verschmelzen, Maße, Bézier-Kurven | ![Mehrere Betten](docs/screenshots/11-betten.png) <br> **Mehrere Betten** – ein Projekt, jedes Bett mit eigener Maschinenart |
| ![Entwurf in 3D](docs/screenshots/12-entwurf-3d.png) <br> **Entwurf in 3D** – auf dem Material zeichnen, mit Fräsergebnis | ![Drehbank](docs/screenshots/13-drehbank.png) <br> **Drehbank** (erste Stufe, noch an keiner echten Drehbank getestet) |
| ![Knoten-Editor](docs/screenshots/14-knoten.png) <br> **Knoten-Editor** – wiederverwendbare Abläufe | ![Kisten in 3D](docs/screenshots/15-kisten-3d.png) <br> **Box-Generator** – eine Schatzkiste, per Klick geöffnet |
| ![Deko-Aufsteller](docs/screenshots/16-aufsteller.png) <br> **Deko-Aufsteller** – 14 Anlässe, mit eigenen Namen | ![Handbuch](docs/screenshots/17-handbuch.png) <br> **Handbuch** – 168 Seiten mit Bildern, im Programm |

Download: [Releases](https://github.com/Andys-3D-World/cnc-craft/releases) · Was sich geändert hat: [CHANGELOG.md](CHANGELOG.md)

## ⚠️ Sicherheit und Haftung

CNC-Maschinen, Laser und Plasmaschneider können schwere Verletzungen, Brände und Sachschäden verursachen.

- **Laser nie unbeaufsichtigt laufen lassen**, passende Laserschutzbrille tragen, Feuerlöscher griffbereit, gut lüften
  (Rauch von Kunststoffen kann giftig sein – PVC/Vinyl niemals lasern).
- Jede Maschine braucht einen **echten Not-Aus-Schalter** (Hardware). Die Stopp-Knöpfe im Programm ersetzen ihn nicht –
  eine abbrechende USB- oder WLAN-Verbindung kann jederzeit passieren.
- Neue Jobs zuerst **ohne Werkstück bzw. mit wenig Leistung** testen, Simulation und Rahmen-Fahrt nutzen.
- Einstellungen der Steuerung (Schritte/mm, Endschalter, Leistung) vor dem ersten Job prüfen.

CNC Craft ist eine Beta-Version und wird **ohne jede Gewährleistung** bereitgestellt, so weit es das Gesetz erlaubt
(siehe Abschnitte 15 und 16 der [GPLv3](LICENSE)). Die Verantwortung für den sicheren Betrieb der Maschine liegt beim
Betreiber.

## ❤️ CNC Craft unterstützen

CNC Craft ist kostenlos und bleibt es auch. Wenn dir das Programm hilft und du die Weiterentwicklung
unterstützen möchtest, freue ich mich über einen Kaffee:

[![Ko-fi](https://img.shields.io/badge/Ko--fi-CNC%20Craft%20unterst%C3%BCtzen-ff5e5b?logo=ko-fi&logoColor=white)](https://ko-fi.com/andys3dworld)
[![GitHub Sponsors](https://img.shields.io/badge/GitHub%20Sponsors-Andys--3D--World-ea4aaa?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/Andys-3D-World)

Genauso hilfreich und kostenlos: ⭐ Stern auf GitHub vergeben, Fehler melden ([Issues](https://github.com/Andys-3D-World/cnc-craft/issues))
und das Programm weitererzählen – z. B. über meine Videos auf YouTube, TikTok und Instagram („Andys 3D World“).

Unterstützung ist freiwillig – alle Funktionen sind für alle frei, es gibt keine Bezahl-Version.

## 🤝 Mitwirken

Jede Hilfe ist willkommen: Fehler melden und Ideen vorschlagen unter [Issues](https://github.com/Andys-3D-World/cnc-craft/issues)
oder [Discussions](https://github.com/Andys-3D-World/cnc-craft/discussions),
Übersetzungen verbessern (`src/i18n/lang/*.json`) oder neue Boards und Maschinen testen.

**Läuft es mit deiner Maschine?** [Sag uns](https://github.com/Andys-3D-World/cnc-craft/issues/new?template=machine_report.yml), was
du benutzt und was klappt. Gemeldete Maschinen stehen in der Liste
[Getestete Maschinen](https://andys-3d-world.github.io/cnc-craft/de/machines.html).

**Mit KI entwickelt:** CNC Craft wird von Andreas Piaszek (Andys 3D World) entwickelt. Beim Programmieren hilft das
KI-Werkzeug [Claude Code](https://claude.com/claude-code) von Anthropic – ohne diese Hilfe wäre CNC Craft nicht so weit.
Ideen, Planung und Entscheidungen kommen von mir. Jede Änderung wird von mir geprüft. Was an einer echten Maschine oder
einem echten Board getestet ist und was noch nicht, steht bei jeder Änderung im [Changelog](CHANGELOG.md) und im
Release-Text. Commits, an denen die KI mitgeschrieben hat, sind mit „Co-Authored-By: Claude“ gekennzeichnet.

## Selbst bauen

Voraussetzungen: [Rust](https://rustup.rs) und [Node.js](https://nodejs.org) (LTS, nur für die kurzen Befehle und die Pakete).
Unter Linux dazu ein paar Pakete, bei Debian und Ubuntu:
`sudo apt install build-essential pkg-config libudev-dev libxkbcommon-dev libwayland-dev libclang-dev libgtk-3-dev`

```bash
npm install            # einmalig
npm run native         # bauen und starten
npm run native:pack    # Installationsdatei bauen
```

Das Programm liegt in `native/`, seine Rechnungen und Maschinen-Verbindungen in `core/`. Die fertigen Dateien liegen danach
in `native/target/release/bundle/`. Node.js und das Kommandozeilen-Werkzeug von Tauri packen nur die Installationsdateien; im
Programm selbst steckt beides nicht. Der Quelltext des alten Programms bis 0.5.2 steht unter der Git-Markierung `before-tauri-cleanup`.

Installationsdateien für alle Systeme baut die GitHub-Action `.github/workflows/native-release.yml`
(Reiter „Actions“ → „Release bauen (nativ)“ → „Run workflow“). Das Ergebnis landet als Entwurf unter „Releases“.

## Lizenz

CNC Craft ist freie Software: Du darfst es benutzen, weitergeben und verändern – unter den Bedingungen der
**GNU General Public License Version 3** (oder einer späteren Version), siehe [LICENSE](LICENSE).
Copyright © 2026 Andys 3D World.

Teile anderer Projekte (alle Open Source) stehen in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), die vollen
Lizenztexte aller eingebauten Bibliotheken im Programm unter ⓘ → „Lizenzen“. Enthalten sind die GRBL-Firmware (`core/firmware/`, GPLv3) und der STEP-Import mit
[occt-import-js](https://github.com/kovacsv/occt-import-js) und [Open CASCADE Technology](https://www.opencascade.com)
(`public/occt/`, LGPL 2.1), dazu 112 freie Schriften für das Text-Werkzeug (`public/fonts/`, SIL Open Font License 1.1
oder Apache 2.0, Lizenztexte neben den Dateien). Einige Dateien sind Rust-Übersetzungen von Open-Source-Bibliotheken oder
nach solchen geschrieben (polygon-clipping, earcut, MeerK40t, der QR-Code-Generator von Project Nayuki – MIT- und ISC-Lizenz). Das Text-Werkzeug kann außerdem jede auf dem Rechner installierte Schrift nutzen.

Genannte Produkt- und Firmennamen (z. B. LightBurn, Estlcam, OpenBuilds, MKS, BIGTREETECH, Sienci Labs,
V1 Engineering, Keyestudio, Arduino, xTool, Ruida) gehören ihren
jeweiligen Inhabern und dienen nur zur Beschreibung, mit welchen Programmen und Maschinen CNC Craft vergleichbar
bzw. kompatibel ist. CNC Craft ist mit keinem dieser Hersteller verbunden.

## Datenschutz

CNC Craft sammelt keine Daten und hat keine Telemetrie. Das sind die Netzwerk-Verbindungen:

- **Update-Prüfung:** einmal am Tag eine Anfrage an die GitHub-API (`api.github.com`), welche Version die neueste
  ist. Dabei werden keine Daten über dich, deine Zeichnungen oder Maschinen gesendet – GitHub sieht nur die
  üblichen Verbindungsdaten (IP-Adresse). Abschalten: ⓘ oben rechts → „Beim Start automatisch prüfen“.
- **Deine eigenen Geräte im Heimnetz:** Maschinen (Telnet/WLAN), Kameras und die 📡-Suche verbinden sich nur mit
  Geräten in deinem lokalen Netzwerk und nur, wenn du das auslöst.
- **Handy-Ansicht:** nur solange du sie eingeschaltet hast, bietet CNC Craft Geräten im Heimnetz eine kleine Seite an
  (mit Code, nicht verschlüsselt). Den Port (8470–8479) nie ins Internet freigeben.
- **KI-Zugriff (MCP):** ab Werk aus. Schaltest du ihn ein, kann ein KI-Programm auf deinem Rechner (z. B. Claude) die
  Zeichnung lesen und ändern. CNC Craft lauscht dabei nur auf deinem eigenen Rechner; das KI-Programm schickt das Gelesene
  aber meist an seinen Anbieter.
- **Update installieren:** nur wenn du auf „Jetzt aktualisieren“ klickst, wird die neue Version von GitHub geladen.
- **Smarte Werkstatt und Werkstatt-Sync:** nur wenn du sie einrichtest (Shelly, Tasmota, Home Assistant …, Sync-Ordner).
- **Links** (Firmware-Downloads, Hilfe, Fehler melden) öffnen sich nur auf Klick in deinem Browser.

Einstellungen und Bibliotheken bleiben auf deinem Rechner (App-Datenordner, siehe ⓘ).

Ausführlich (Deutsch/English): [PRIVACY.md](PRIVACY.md)

## Code Signing Policy

**Stand:** Die Windows-Dateien sind **nicht signiert**, deshalb zeigt SmartScreen eine Warnung. Kostenlose Signierung für
Open-Source-Projekte (zum Beispiel bei der [SignPath Foundation](https://signpath.org)) setzt ein bekannteres Projekt voraus,
das muss also warten, bis CNC Craft gewachsen ist. Die Updates im Programm sind mit dem eigenen Schlüssel des Projekts
unterschrieben. Für die veröffentlichten Programme gilt:

- **Committers and reviewers:** [Andys-3D-World](https://github.com/Andys-3D-World) (Andreas Piaszek)
- **Approvers:** [Andys-3D-World](https://github.com/Andys-3D-World) (Andreas Piaszek)
- Veröffentlicht werden nur Programme, die automatisch aus dem Quellcode dieses Repositorys gebaut wurden
  (GitHub Actions, `.github/workflows/native-release.yml`). Jede Veröffentlichung wird vorher von Hand freigegeben.
- Alle Beteiligten nutzen Zwei-Faktor-Anmeldung bei GitHub.

**Privacy policy (English):** This program will not transfer any information to other networked systems unless
specifically requested by the user or the person installing or operating it. The only automatic connection is a
daily update check against the public GitHub API, which can be turned off in the app (ⓘ → “Check automatically
at start”). Connections to machines, cameras and the 📡 network search only go to devices in the user's local
network and only when the user starts them.
