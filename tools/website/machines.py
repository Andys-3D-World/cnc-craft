# CNC Craft – page "Tested machines" (docs/machines.html, docs/de/machines.html), built by build.py.
#
# Only machines that somebody really used with CNC Craft, and only what that person said or what the console output of the
# report shows ("Done - 6469 lines, 0 errors"). Never fill gaps with guesses: leave a field empty instead. New reports come as issues with the label "tested machine"
# (.github/ISSUE_TEMPLATE/machine_report.yml, or "Report my machine" in the program, native/src/okwin.rs).
#
# One entry: kind (router, laser, plasma, plotter, lathe, board), name, board, firmware, conn ("usb", "net"), ok / partly / no
# (keys of WORKS), version of CNC Craft, date, src (issue or discussion on GitHub, or "own" = tried by the developer), note (en, de).
# No names of users: the link leads to their report.
import html

WORKS = {
    "connect": ("Connecting and jogging", "Verbinden und von Hand fahren"),
    "home": ("Homing and zero point", "Referenzfahrt und Nullpunkt"),
    "stop": ("Pause and Stop", "Pause und Stopp"),
    "mill": ("Milling", "Fräsen"),
    "laser": ("Laser cutting and engraving", "Lasern (Schneiden, Gravieren)"),
    "plasma": ("Plasma cutting", "Plasma schneiden"),
    "plotter": ("Plotter (pen or knife)", "Plotter (Stift oder Messer)"),
    "rotary": ("Rotary axis", "Drehachse"),
    "tool": ("Tool change", "Werkzeugwechsel"),
    "probe": ("Probing and height map", "Antasten und Höhenkarte"),
    "lasercut": ("Laser cutting", "Laser schneiden"),
    "conn": ("Connecting", "Verbinden"),
    "job": ("Jobs run to the end", "Jobs laufen bis zum Ende"),
    "resume": ("Resuming a stopped job", "Abgebrochenen Job fortsetzen"),
    "flash": ("Flashing the firmware", "Firmware flashen"),
    "wifi": ("Wi-Fi setup", "WLAN einrichten"),
}
KINDS = {
    "router": ("🛠️", "CNC router", "CNC-Fräse"),
    "laser": ("🔦", "Laser", "Laser"),
    "plasma": ("🔥", "Plasma cutter", "Plasmaschneider"),
    "plotter": ("🖊️", "Plotter", "Plotter"),
    "lathe": ("🔩", "Lathe", "Drehbank"),
    "board": ("🔌", "Board", "Board"),
}
CONN = {"usb": ("USB", "USB"), "net": ("Wi-Fi", "WLAN"), "bt": ("Bluetooth", "Bluetooth")}

MACHINES = [
    dict(kind="router", name="OpenBuilds LEAD 1515", board="OpenBuilds BlackBox", firmware="GRBL 1.1g", conn=["usb"],
         ok=["connect", "mill", "job", "resume"], version="0.6.6", date="2026-12", src=["issues/17", "issues/32", "issues/33", "issues/36"],
         note=("V-carving with a flat bottom and parts made of foam, on Windows 11. Several improvements for routers come from these reports.",
               "V-Gravur mit flachem Boden und Teile aus Schaumstoff, unter Windows 11. Aus diesen Meldungen sind mehrere Verbesserungen für Fräsen entstanden.")),
    dict(kind="router", name=("Own build", "Eigenbau"), board="Arduino Uno + CNC Shield", firmware="GRBL", conn=["usb"],
         ok=["mill"], version="0.4.1", date="2026-11", src="own",
         note=("Aluminium parts with a 4 mm end mill, 8 mm deep, over several beds.",
               "Teile aus Aluminium mit einem 4-mm-Fräser, 8 mm tief, über mehrere Betten.")),
    dict(kind="laser", name=("Laser with FluidNC", "Laser mit FluidNC"), board="6 Pack StepStick XYZABC", firmware="FluidNC 4.1.1", conn=["usb"],
         ok=["conn", "job", "lasercut"], version="0.6.9", date="2026-12", src=["issues/25", "discussions/40"],
         note=("Several faults with FluidNC were found and fixed on this machine.",
               "An dieser Maschine wurden mehrere Fehler mit FluidNC gefunden und behoben.")),
    dict(kind="laser", name=("Laser, 410 × 400 mm", "Laser, 410 × 400 mm"), board="MKS DLC32", firmware="GRBL 1.3a (MKS)", conn=["bt"],
         ok=["conn", "job"], version="0.5.0", date="2026-12", src=["issues/13", "issues/14"],
         note=("Two jobs with 640 and 780 lines ran without errors. Jogging into the minus after setting the zero point was fixed in 0.5.1.",
               "Zwei Jobs mit 640 und 780 Zeilen liefen ohne Fehler durch. Das Fahren ins Minus nach dem Nullpunkt ist seit 0.5.1 behoben.")),
    dict(kind="laser", name=("CNC Laser 6550, 5.5 W diode, 650 × 500 mm", "CNC Laser 6550, 5,5-W-Diode, 650 × 500 mm"),
         board="CAMXTOOL 2AXIS V1.0 (ATmega328P, CH340)", firmware="GRBL 1.1f", conn=["usb"],
         ok=["home", "laser"], version="0.7.1", date="2026-12", src=["issues/42"],
         note=("On Linux. “Frame with laser light” works on this laser, too.",
               "Unter Linux. Auch „Rahmen mit Laserlicht“ klappt an diesem Laser.")),
    dict(kind="board", name="MKS DLC32 MAX", board="", firmware="MKS 1.0.10, grblHAL", conn=["usb", "net"],
         ok=["connect", "home", "wifi", "flash"], version="0.5.1", date="2026-12", src="own",
         note=("With this board the Wi-Fi setup and the flashing guides were made.",
               "Mit diesem Board sind die WLAN-Einrichtung und die Anleitungen zum Flashen entstanden.")),
]

TEXT = {
    "en": dict(
        title="Tested machines", file="machines.html",
        desc="Machines and boards that people really use with CNC Craft: CNC routers, lasers, plasma cutters and controllers, and what works with them.",
        lead="These machines have really run with CNC Craft. The list only contains what somebody tried and told us, or what the log of their report shows. CNC Craft collects no data, so we don't know about any others.",
        gap="<b>Your machine is not here?</b> That only means that nobody has reported it yet. CNC Craft has profiles for many more machines, see the list in the program.",
        ask="Which machine do you use?", askl="Tell us which machine you use and what works. That helps everyone who has the same one. It takes two minutes and needs a free GitHub account.",
        btn="✅ Report my machine", all="All reports on GitHub", inapp="In the program: ⓘ at the top right, then “Report my machine”. Machine, board and firmware are already filled in there.",
        safe="Even with a machine from this list: please try the first job without a workpiece, with your hand on the switch that cuts the power.",
        works="works", partly="works partly", no="does not work", since="CNC Craft", report="Report", own="Tried by the developer", back="← Back to CNC Craft"),
    "de": dict(
        title="Getestete Maschinen", file="machines.html",
        desc="Maschinen und Boards, die wirklich mit CNC Craft laufen: CNC-Fräsen, Laser, Plasmaschneider und Steuerungen, und was damit klappt.",
        lead="Diese Maschinen sind wirklich schon mit CNC Craft gelaufen. In der Liste steht nur, was jemand ausprobiert und uns gesagt hat oder was das Protokoll in der Meldung zeigt. CNC Craft sammelt keine Daten, von anderen wissen wir also nichts.",
        gap="<b>Deine Maschine fehlt?</b> Das heißt nur, dass sie noch niemand gemeldet hat. CNC Craft hat Profile für viele weitere Maschinen, siehe die Liste im Programm.",
        ask="Mit welcher Maschine arbeitest du?", askl="Sag uns, welche Maschine du hast und was damit klappt. Das hilft allen, die dieselbe haben. Es dauert zwei Minuten und braucht ein kostenloses GitHub-Konto.",
        btn="✅ Meine Maschine melden", all="Alle Meldungen auf GitHub", inapp="Im Programm: ⓘ oben rechts, dann „Meine Maschine melden“. Maschine, Board und Firmware sind dort schon ausgefüllt.",
        safe="Auch bei einer Maschine aus dieser Liste: Den ersten Job bitte ohne Werkstück laufen lassen, mit der Hand am Schalter, der den Strom trennt.",
        works="klappt", partly="klappt teils", no="geht nicht", since="CNC Craft", report="Meldung", own="Vom Entwickler ausprobiert", back="← Zurück zu CNC Craft"),
}


def pick(v, i):
    return v[i] if isinstance(v, tuple) else v


def card(m, lang, gh):
    i, t, e = (lang == "de") * 1, TEXT[lang], html.escape
    ico, *kind = KINDS[m["kind"]]
    facts = [pick(m["board"], i), pick(m["firmware"], i), ", ".join(CONN[c][i] for c in m["conn"])]
    marks = "".join(f'<li class="{cls}">{sign} {e(WORKS[k][i])}<span class="vh"> – {t[cls]}</span></li>'
                    for cls, sign in (("works", "✓"), ("partly", "◐"), ("no", "✗")) for k in m.get({"works": "ok"}.get(cls, cls), []))
    if m["src"] == "own":
        src = t["own"]
    else:
        src = f'{t["report"]}: ' + ", ".join(f'<a href="{gh}/{s}">#{s.split("/")[1]}</a>' for s in m["src"])
    return (f'      <article class="card mach"><p class="kind">{ico} {e(kind[i])}</p><h2>{e(pick(m["name"], i))}</h2>'
            f'<p>{" · ".join(e(f) for f in facts if f)}</p><ul>{marks}</ul><p>{e(m["note"][i])}</p>'
            f'<p class="src">{t["since"]} {e(m["version"])} · {src}</p></article>')


def page(lang, base, css, site, gh, soon):
    t = TEXT[lang]
    path = "de/" if lang == "de" else ""
    cards = "\n".join(card(m, lang, gh) for m in MACHINES)
    return f'''<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{t["title"]} – CNC Craft</title>
<meta name="description" content="{t["desc"]}">
<link rel="canonical" href="{site}{path}{t["file"]}">
<link rel="alternate" hreflang="en" href="{site}{TEXT["en"]["file"]}">
<link rel="alternate" hreflang="de" href="{site}de/{TEXT["de"]["file"]}">
<link rel="alternate" hreflang="x-default" href="{site}{TEXT["en"]["file"]}">
<link rel="icon" type="image/png" href="{base}assets/favicon.png">
<meta name="theme-color" content="#111019">
<style>{css}</style>
</head>
<body>
<header class="top">
  <div class="wrap">
    <a class="brand" href="./"><img src="{base}assets/icon-68.webp" alt="" width="34" height="34">CNC <b>Craft</b></a>
    <nav class="nav"><a class="lang" href="{"../" if lang == "de" else "de/"}{t["file"]}">{"English" if lang == "de" else "Deutsch"}</a></nav>
  </div>
</header>
<main>
<section>
  <div class="wrap">
    <h1 class="sub-h1">{t["title"]}</h1>
    <p class="lead">{t["lead"]}</p>
    <div class="grid machs">
{cards}
    </div>
    <p class="lead" style="margin:24px 0 0">{t["gap"]}</p>
  </div>
</section>
<section class="alt">
  <div class="wrap">
    <h2>{t["ask"]}</h2>
    <p class="lead">{t["askl"]}</p>
    <div class="cta" style="justify-content:flex-start">
      <a class="btn primary" href="{gh}/issues/new?template=machine_report.yml">{t["btn"]}</a>
      <a class="btn" href="{gh}/issues?q=label%3A%22tested+machine%22">{t["all"]}</a>
    </div>
    <p class="dl-note">{t["inapp"]}{soon}</p>
    <div class="warn" style="margin-top:28px">{t["safe"]}</div>
    <p style="margin-top:28px"><a href="./">{t["back"]}</a></p>
  </div>
</section>
</main>
</body>
</html>
'''
