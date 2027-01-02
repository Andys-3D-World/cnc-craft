# CNC Craft

🇬🇧 **English** · 🇩🇪 [Deutsch](README.de.md) · 🌐 **Website: [andys-3d-world.github.io/cnc-craft](https://andys-3d-world.github.io/cnc-craft/)** <img src="https://andys-3d-world.github.io/cnc-craft/assets/greeting/readme-en.svg" alt="">

Free, open-source software for **laser engravers, CNC routers and plasma cutters** (also for vinyl and pen plotters and,
as a first stage, lathes) – design, CAM and machine control in one app, so you no longer switch between three programs.
Runs on macOS, Windows and Linux. Written in Rust, drawn by the graphics card, without a web view.

**Status: 0.7.4 Beta** – a program of its own without a web view since 0.6.0. Please test, report bugs, and try machines without a workpiece / at low power first.

![CNC Craft – drawing and toolpaths](docs/screenshots/en/01-design-router.png)

## Features

**Design & import**
- Drawing tools with Bézier curves and node editing, text with 110+ included fonts, single-line fonts and all system fonts,
  dimensions and constraints, booleans (weld, score), patterns, duplicate / “fill the bed”, linked copies
  that follow their original, nesting (also into offcuts)
- Like in a CAD program: type exact sizes while drawing, command line, snap points, sketch constraints, join, stretch,
  corner and offset tools
- Shape library, QR codes, barcodes, serial numbers and variable text
- Several projects open at the same time, and several beds per project (like build plates in a slicer), each with its own machine type
- **91 generators** in a window with search and pictures: boxes with finger joints (35 types – also put together by yourself in a plan, from a cabinet with drawers and doors to a treasure chest, a
  parts bin, an electronics enclosure and a bottle carrier), jigsaw puzzles, standing decorations for 14 occasions with your own names, layered
  ornaments, decoration ornaments for every season (also with two layers and a landscape), 3D slot
  ornaments, word tile ornaments, shadow boxes / light arches with LED cut-outs and stand, letter
  toppers, birth letters (name, date and birth data with own pictures), birdhouses, mandalas, one-piece names with
  symbols, gears (spur gears, racks, belt pulleys, chain sprockets – with bore and keyway), living hinges, rulers and
  clock faces, wood joints (finger joints, dovetails), slot-together shelves, slat walls, vent grilles,
  labels, keychains and three-layer photo frames for every season; plug-together things for the home such as lamps, phone and
  headphone stands, laptop stands, book stands, jewellery stands, egg holders, cutting boards, coat racks, wine racks, trays, clocks, money boxes, plant stands and a stool; game boards, brain teasers, spinning tops, a marble run, slot-together animals and vehicles, a weaving loom and a
  dice tower; village houses, candle arches, mobiles and Advent calendars; workshop gauges and workpiece clamps; garden houses, wind spinners, signs, fence panels and a fire basket for plasma; tubes cut to fit, wing ribs, word
  pictures, LED signs and more – all with a 3D view in real materials, where lids, doors and drawers open with a click, and with cards for your own text,
  patterns and several copies
- **Parts and your own generators:** bolt circle, front panel, belt shape, spoked wheel, pipe clamp, arched window and
  more with sliders – each is a short template you can change, save and pass on as a file
- Bend text and logos: circle arc, arch, wave, wedge, magnifier, swirl, into a shape or along a line – can be changed again later
- Calculate in every number field (`100/3`) and give sizes a name
- 3D models: repair, cut in two, join or subtract bodies, or turn them into slot-together ribs, stacked layers, wall pictures or papercraft
- Import SVG, DXF, PDF, EPS, PLT, LightBurn projects (.lbrn2) and images (cut out, trace outlines, centerlines or every colour as its own shape, or draw a
  photo with lines), 3D models as STL, 3MF, OBJ, PLY, GLB and STEP, G-code back to shapes – big files
  are read in background threads; re-import a changed drawing and keep all settings of its shapes
- Split a large part into pieces with joints (puzzle knobs, fingers or butt joint) – router, laser and plasma
- Mill long boards in sections and move them along on locating pins (router)
- Material with its own dimensions and fixed clamping places (vise, stop): zero with one click, nothing moves
- Design in 3D too, with the milled result under the drawing; simple 3D bodies from the drawing (extrude)
- Tool magazine with places (automatic not tested yet)
- Cutting plan: spread a parts list over as few sheets as possible, with grain, edge banding and leftovers
- Lathe (first stage, not tried on a real lathe yet): facing, roughing, finishing, grooves, drilling, boring, threads, parting off
- 3D view of the finished parts, node graph for reusable workflows
- AI access (off by default): Claude can draw, use the generators and the node graph in the running program over MCP –
  designs only, never the machine. Switch and setup: Set up → Program

**Router (CAM)**
- Tool library like in Estlcam (end mills, ball, V-bits, chamfer, round-over bits, drills, thread mills …), sorted by material,
  with a window of common bits and starting values, tool import from Fusion 360, VCarve and Aspire,
  material database with cutting data, tool wear compensation, tool coating
- Outside / inside / on-line, pockets, adaptive clearing, finishing pass, ramp entry, holding tabs, onion skin, dogbones,
  drilling, counterbores, chamfers, rounded edges, facing and spoilboard surfacing, V-carve & inlay, photo with a V-bit, flutes, surface patterns, T-slots and keyholes, raised lettering, mouldings, trochoidal contours, rest machining, thread milling
  (internal/external), several operations per shape
- Two-sided milling: front, turn the workpiece over on dowel pins, back (2.5D and 3D models)
- G-code files for GRBL, LinuxCNC, Mach3 and Mach4, in millimetres or inches; own G-code lines at the start, in between and at the end
- Circuit boards from Gerber and drill files: isolation paths or all unused copper, holes, outline, both sides with alignment pins, solder mask and lettering
- Says before the start when a cutter is too thick for a hole or does not get into gaps, and names one that fits
- 3D milling from 3D models and reliefs from images or text (roughing and finishing, whole or selected faces only), automatic split into cut-outs, holes and pockets,
  face stock on both sides
- **Rotary axis for milling** (along X or Y): engrave, contours, pockets, V-carve and drilling on round parts;
  3D models all around (4th axis simultaneous) or from several sides (indexing), twisted rods, square bars turned round;
  square and rectangular tubes with cuts that run around the corners (off by default, not tried on a real machine yet)
- Tool change with tool length measurement, re-measure during long jobs, probing in Z and X/Y (corner, edge, centre), crooked sheets (the job turns along), height map, drilling cycles
  G81–G89 on GRBL, slower feed in tight curves

**Laser**
- Layers like in LightBurn (fill, line, cut, fill + line) with cut order, lead-ins, cut width compensation and holding tabs; each layer can be
  switched off
- Every layer can be hidden, locked or faded while you draw; on request each part is engraved and cut out completely
  before the next one starts
- Frame with weak laser light while you hold a button; curved parts, where the head follows the curve in Z
- Image engraving with 14 styles, tone curve, auto enhance and before/after preview – adjusted on the graphics card
- Material view with 29 materials (wood, plywood, MDF, acrylic, laminate, raw and anodized aluminium, brass, steel,
  stainless, slate …), material presets incl. fibre laser, test grid,
  your own presets, lower power in corners for lasers without M4
- Rotary for tumblers and bottles, camera alignment and material detection

**Plasma**
- Kerf compensation, lead-ins, pierce points, material presets (40 A / 60 A air plasma), sheet height probing,
  torch height control (THC), lead-outs, heat spreading, pierce counter, alignment of tilted sheets
- Test cuts, slower corners, small holes, edge start, resume in the middle of a cut, height map for wavy sheet, cutting up the scrap
- Shortest cut order, rapids go around parts already cut, remnant sheet management (used areas are not cut again)

**Plotter**
- Vinyl cutters with a drag knife (offset and corner swivel are calculated) and pen plotters, over HPGL or G-code

**Simulation**
- 3D simulation on the graphics card – smooth even with millions of moves – with time, distance, cost calculator
- **Live material removal:** watch the stock being milled away with cutter, collet and spindle, laser burn marks
  and cuts, plasma kerf – also on the rotary axis, where the part turns; works live during the real job too
- Collision warnings: rapid moves into material, shank or collet touching the stock – with the G-code line
- Section view: cut the milled part open at any place
- G-code editor (also while a job runs), click a toolpath to jump to its line, resume a job from any line or tool change
- Connection, jog, status and position on the same page

**Machine control**
- GRBL / grblHAL / FluidNC / Grbl_ESP32 (USB and Wi-Fi), Marlin, Ruida (CO₂), K40 (M2 Nano)
- Several machines at once (e.g. laser via USB and router via Wi-Fi), jobs keep running in the background,
  “Stop all” stops every machine
- Jogging limited to the bed, spindle, laser test fire, overrides 10–200 %, input indicators for limit switches and probes
- Spindle inverter (VFD) over Modbus RTU/TCP, smart workshop (dust extractor, compressor … switch with the job),
  the computer stays awake during a job
- Camera (USB webcam or IP camera): watch, photo/video, camera image under the drawing
- Macros that calculate and can be offered after connecting, homing or a finished job; watched folder for G-code
  from other programs; jogging with buttons, gamepad or keyboard, also axes A–C
- Dry run with the tool off, job list, spindle warm-up, maintenance and running times, time lapse with the camera
- View with large buttons for a touch screen; phone view in the home network (position, progress, Pause, Stop) – off by default, protected by a code

**Setup help**
- Network search for machines on Wi-Fi/LAN, Wi-Fi setup right from the app (incl. the board's own Wi-Fi)
- Machine settings ($$) explained in plain words, with backup/restore and factory reset
- Flash boards (ESP32/ESP32-S3 incl. grblHAL Web Builder .zip, Arduino UNO/Nano with GRBL 1.1h)
- **Wiring diagrams for 18 boards** – Arduino CNC Shield V3, Nano + CNC Shield V4, MKS DLC32 V2.1 and MAX,
  PiBot V4.96 Pro and V5.88 Ultra, 6 Pack and 6 Pack Integrated, Jackpot and Jackpot3, BTT SKR Pro and Rodent,
  OpenBuilds BlackBox 4X and X32, Sienci SuperLongBoard, Arduino Mega + RAMPS, Ruida RDC6445G and RDC6442G –
  drawn like the real boards, with external drivers,
  inductive NPN/PNP sensors, rotary, displays and VFD wiring

**Everything else**
- Manual inside the program (F1): 168 pages with pictures in 11 languages, with a search; a “?” in the windows opens the
  right page
- Ask to save before closing, autosave and crash recovery, report a bug from inside the app
- Libraries for tools, laser layers and plasma cuts with export/import, full backup and workshop sync between two computers
- All settings are also saved to a file and survive updates; update right from the app (signed)
- 11 languages: Deutsch, English, 简体中文, Français, Español, Italiano, Nederlands, Polski, Português (Brasil), Čeština, Türkçe
- Millimetres or inches for everything you see and type (project files stay in millimetres; saved G-code files can also be in inches)
- Dark and light mode (☀️ / 🌙 at the top right), the same look on macOS, Windows and Linux, and a size of the controls that fits the screen

## Installation

Download the file for your system from the [latest release](https://github.com/Andys-3D-World/cnc-craft/releases/latest).

- **macOS:** open the `.dmg` and drag CNC Craft into *Applications*. On the first start macOS says “not verified”:
  System Settings → Privacy & Security → “Open Anyway”.
- **Windows:** run `…_x64-setup.exe` (SmartScreen: “More info” → “Run anyway”).
- **Linux:** see below.

### Linux

**AppImage (every distribution, recommended):** one file, updates itself from the app (ⓘ → “Update now”).
Open a terminal (`Ctrl + Alt + T`) and run these lines – they move the file out of *Downloads*, add CNC Craft
to the app menu and give it an icon:

```bash
mkdir -p ~/Applications ~/.local/share/applications ~/.local/share/icons ~/.local/share/mime/packages
mv ~/Downloads/CNC.Craft_*_amd64.AppImage ~/Applications/CNC-Craft.AppImage
chmod +x ~/Applications/CNC-Craft.AppImage
curl -L -o ~/.local/share/icons/cnc-craft.png https://raw.githubusercontent.com/Andys-3D-World/cnc-craft/main/native/icons/128x128.png
cat > ~/.local/share/applications/cnc-craft.desktop <<EOT
[Desktop Entry]
Type=Application
Name=CNC Craft
Comment=Laser, CNC router and plasma – design, CAM and machine control
Exec=$HOME/Applications/CNC-Craft.AppImage %f
MimeType=application/x-cnc-craft-project;
Icon=$HOME/.local/share/icons/cnc-craft.png
Categories=Graphics;Engineering;
Terminal=false
EOT
curl -L -o ~/.local/share/mime/packages/cnc-craft.xml https://raw.githubusercontent.com/Andys-3D-World/cnc-craft/main/native/linux/cnc-craft-mime.xml
update-mime-database ~/.local/share/mime; update-desktop-database ~/.local/share/applications
```

CNC Craft is now in the app menu (KDE, GNOME …), and a double click opens `.cncc` project files. If the AppImage does not start, install FUSE 2
(Debian/Ubuntu: `sudo apt install libfuse2`, Arch/CachyOS: `sudo pacman -S fuse2`).
To remove it: delete `~/Applications/CNC-Craft.AppImage` and `~/.local/share/applications/cnc-craft.desktop`.

**Flatpak (one click, updates by itself):** open <https://andys-3d-world.github.io/cnc-craft/flatpak/cnc-craft.flatpakref> with the software app, or in a terminal:
`flatpak install --user https://andys-3d-world.github.io/cnc-craft/flatpak/cnc-craft.flatpakref`
The USB connection needs the group "dialout" / "uucp" here too (see below).

**Debian / Ubuntu / Mint (.deb):** `sudo apt install ~/Downloads/CNC.Craft_*_amd64.deb`
**Fedora (.rpm):** `sudo dnf install ~/Downloads/CNC.Craft-*.x86_64.rpm` · **openSUSE:** `sudo zypper install ~/Downloads/CNC.Craft-*.x86_64.rpm`
For a new version, download the new file and install it the same way.

**USB connection (serial port):** your user must be allowed to use serial ports – once, then log out and in again:

```bash
sudo usermod -aG dialout $USER     # Debian, Ubuntu, Mint, Fedora
sudo usermod -aG uucp $USER        # Arch, CachyOS, Manjaro
```

## Screenshots

| | |
|---|---|
| ![3D simulation](docs/screenshots/en/02-simulation.png) <br> **Simulation** – watch the material being milled away, with time and G-code | ![Laser](docs/screenshots/en/03-laser.png) <br> **Laser** – layers: engrave (fill) and cut |
| ![Plasma](docs/screenshots/en/04-plasma.png) <br> **Plasma** – cuts, pierce points and lead-ins | ![Wiring diagram](docs/screenshots/en/05-wiring.png) <br> **Wiring diagram** – jumpers for microsteps and a second Y motor |
| ![MKS DLC32 MAX](docs/screenshots/en/06-mks-max.png) <br> **MKS DLC32 MAX** – drawn like the real board | ![External drivers](docs/screenshots/en/07-external-drivers.png) <br> **External drivers** – TB6600 / DM542, hover a wire to highlight it |
| ![Image engraving](docs/screenshots/en/08-image-engraving.png) <br> **Image engraving** – photos with before/after preview | ![Material view](docs/screenshots/en/09-material-view.png) <br> **Material view** – see the result on wood, slate or acrylic |
| ![Shape tools](docs/screenshots/en/10-shape-tools.png) <br> **Shape tools** – booleans, dimensions, Bézier curves | ![Several beds](docs/screenshots/en/11-beds.png) <br> **Several beds** – one project, each bed with its own machine type |
| ![Design in 3D](docs/screenshots/en/12-design-3d.png) <br> **Design in 3D** – draw on the material, with the milled result | ![Lathe](docs/screenshots/en/13-lathe.png) <br> **Lathe** (first stage, not tried on a real lathe yet) |
| ![Node graph](docs/screenshots/en/14-node-graph.png) <br> **Node graph** – reusable workflows | ![Boxes in 3D](docs/screenshots/en/15-boxes-3d.png) <br> **Box generator** – a treasure chest, opened with a click |
| ![Standing decoration](docs/screenshots/en/16-standing-decoration.png) <br> **Standing decorations** – 14 occasions, with your own names | ![Manual](docs/screenshots/en/17-manual.png) <br> **Manual** – 168 pages with pictures, in the program |

Download: [Releases](https://github.com/Andys-3D-World/cnc-craft/releases) · What changed: [CHANGELOG.md](CHANGELOG.md)

## ⚠️ Safety and liability

CNC machines, lasers and plasma cutters can cause serious injuries, fires and property damage.

- **Never leave a laser running unattended**, wear suitable laser safety glasses, keep a fire extinguisher at hand,
  ventilate well (fumes from plastics can be toxic – never laser PVC/vinyl).
- Every machine needs a **real emergency stop switch** (hardware). The stop buttons in the software do not replace it –
  a USB or Wi-Fi connection can drop at any time.
- Test new jobs **without a workpiece or at low power** first, use the simulation and the frame run.
- Check the controller settings (steps/mm, limit switches, power) before the first job.

CNC Craft is beta software and is provided **without any warranty**, to the extent permitted by law
(see sections 15 and 16 of the [GPLv3](LICENSE)). The operator is responsible for running the machine safely.

## ❤️ Support CNC Craft

CNC Craft is free and will stay free. If the software helps you and you'd like to support its development,
I'd be happy about a coffee:

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20CNC%20Craft-ff5e5b?logo=ko-fi&logoColor=white)](https://ko-fi.com/andys3dworld)
[![GitHub Sponsors](https://img.shields.io/badge/GitHub%20Sponsors-Andys--3D--World-ea4aaa?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/Andys-3D-World)

Just as helpful and free: give it a ⭐ on GitHub, report bugs ([Issues](https://github.com/Andys-3D-World/cnc-craft/issues))
and tell others about it – e.g. through my videos on YouTube, TikTok and Instagram (“Andys 3D World”).

Support is voluntary – all features are free for everyone, there is no paid version.

## 🤝 Contributing

Any help is welcome: report bugs and suggest ideas in [Issues](https://github.com/Andys-3D-World/cnc-craft/issues)
or [Discussions](https://github.com/Andys-3D-World/cnc-craft/discussions), improve translations
(`src/i18n/lang/*.json`) or test new boards and machines.

**Does it run with your machine?** [Tell us](https://github.com/Andys-3D-World/cnc-craft/issues/new?template=machine_report.yml) what
you use and what works. Reported machines are in the list of
[tested machines](https://andys-3d-world.github.io/cnc-craft/machines.html).

**Developed with AI:** CNC Craft is developed by Andreas Piaszek (Andys 3D World). The AI tool
[Claude Code](https://claude.com/claude-code) by Anthropic helps with the programming – CNC Craft wouldn't be this far
without it. Ideas, planning and decisions are mine. Every change is reviewed by me. What has been tested on a real machine or
board, and what hasn't yet, is stated for each change in the [changelog](CHANGELOG.md) and the release notes.
Commits co-written by the AI are marked with “Co-Authored-By: Claude”.

## Building from source

Requirements: [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) (LTS, only for the short commands and the packages).
On Linux also some packages, for Debian and Ubuntu:
`sudo apt install build-essential pkg-config libudev-dev libxkbcommon-dev libwayland-dev libclang-dev libgtk-3-dev`

```bash
npm install            # once
npm run native         # build and start
npm run native:pack    # build the installer
```

The program is in `native/`, its calculations and machine connections are in `core/`. The finished files end up in
`native/target/release/bundle/`. Node.js and the Tauri command-line tool only make the packages; the program itself contains
neither. The source code of the old program up to 0.5.2 is under the git tag `before-tauri-cleanup`.

Installers for all systems are built by the GitHub Action `.github/workflows/native-release.yml`
(“Actions” tab → “Release bauen (nativ)” → “Run workflow”). The result appears as a draft under “Releases”.

## License

CNC Craft is free software: you may use, share and modify it under the terms of the
**GNU General Public License version 3** (or any later version), see [LICENSE](LICENSE).
Copyright © 2026 Andys 3D World.

Parts of other projects (all open source) are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and the full
licence texts of all built-in libraries are in the app: ⓘ → “Licences”. Included are the GRBL firmware (`core/firmware/`, GPLv3) and the STEP import with
[occt-import-js](https://github.com/kovacsv/occt-import-js) and [Open CASCADE Technology](https://www.opencascade.com)
(`public/occt/`, LGPL 2.1), plus 112 free fonts for the text tool (`public/fonts/`, SIL Open Font License 1.1 or
Apache 2.0, licence texts next to the files). Some files are Rust translations of open-source libraries or were written
after one (polygon-clipping, earcut, MeerK40t, the QR Code generator by Project Nayuki – MIT and ISC licences). The text tool can also use every font installed on your computer.

Product and company names mentioned (e.g. LightBurn, Estlcam, OpenBuilds, MKS, BIGTREETECH, Sienci Labs,
V1 Engineering, Keyestudio, Arduino, xTool, Ruida) belong to their
respective owners and are only used to describe which programs and machines CNC Craft is comparable or compatible
with. CNC Craft is not affiliated with any of these manufacturers.

## Privacy

CNC Craft collects no data and has no telemetry. These are the network connections:

- **Update check:** once a day a request to the GitHub API (`api.github.com`) asking which version is the newest.
  No data about you, your drawings or machines is sent – GitHub only sees the usual connection data (IP address).
  Turn off: ⓘ top right → “Check automatically at start”.
- **Your own devices on your home network:** machines (Telnet/Wi-Fi), cameras and the 📡 search only connect to
  devices on your local network and only when you start it.
- **Phone view:** only while you have switched it on, CNC Craft offers a small page to devices on your local network
  (code needed, not encrypted). Never open its port (8470–8479) to the internet.
- **AI access (MCP):** off by default. When you switch it on, an AI program on your computer (e.g. Claude) can read and
  change the drawing. CNC Craft only listens on your own computer; the AI program usually sends what it reads to its provider.
- **Installing an update:** only when you click “Update now”, the new version is downloaded from GitHub.
- **Smart workshop and workshop sync:** only if you set them up (Shelly, Tasmota, Home Assistant …, sync folder).
- **Links** (firmware downloads, help, bug report) only open in your browser when you click them.

Settings and libraries stay on your computer (app data folder, see ⓘ).

Details (German/English): [PRIVACY.md](PRIVACY.md)

## Code Signing Policy

**Status:** the Windows installers are **not signed**, so SmartScreen shows a warning. Free code signing for open source
projects (such as the [SignPath Foundation](https://signpath.org)) needs a better known project, so this has to wait until
CNC Craft has grown. The updates inside the app are signed with the project's own key. For the programs we publish:

- **Committers and reviewers:** [Andys-3D-World](https://github.com/Andys-3D-World) (Andreas Piaszek)
- **Approvers:** [Andys-3D-World](https://github.com/Andys-3D-World) (Andreas Piaszek)
- Only programs built automatically from the source code of this repository are published
  (GitHub Actions, `.github/workflows/native-release.yml`). Every release is approved by hand beforehand.
- Everyone involved uses two-factor authentication on GitHub.

**Privacy policy:** This program will not transfer any information to other networked systems unless
specifically requested by the user or the person installing or operating it. The only automatic connection is a
daily update check against the public GitHub API, which can be turned off in the app (ⓘ → “Check automatically
at start”). Connections to machines, cameras and the 📡 network search only go to devices in the user's local
network and only when the user starts them.
