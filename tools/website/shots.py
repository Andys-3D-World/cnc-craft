# CNC Craft – takes the screenshots for README and website from the real program, in German and English
# Usage:  python3 tools/website/shots.py <out dir> [scene …]     (first: cd native && cargo build --release)
#         LANGS=en python3 tools/website/shots.py <out dir> box  only one language
#         python3 tools/website/shots.py <out dir> gallery       the generators of the website (<out>/gen/<name>.png)
# Result: <out>/de/<scene>.png and <out>/en/<scene>.png (2880 x 1800 on a Retina screen), then: pictures.py <out dir>
#
# Every scene builds its own drawing (native/src/lookscene.rs), so the pictures always look the same and never show anything
# of the person who takes them: the program runs with an empty home folder and its own settings file. A window shows up for
# some seconds per picture; nothing is connected or sent.
import json, math, os, struct, subprocess, sys, tempfile, zlib

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
APP = os.environ.get("CNC_APP", f"{ROOT}/native/target/release/cnc-craft-native")
OUT = os.path.abspath(sys.argv[1])
TMP = tempfile.mkdtemp(prefix="cnc-shots-")


def landscape(path, w=1200, h=800):
    """a drawn mountain lake for the image engraving (no photo of anybody)"""
    def ridge(x, base, peaks):
        p = [(0, base)] + peaks + [(w, base)]
        for (x0, y0), (x1, y1) in zip(p, p[1:]):
            if x0 <= x <= x1:
                return y0 + (y1 - y0) * (x - x0) / max(1, x1 - x0)
        return base
    far = [(180, 400), (330, 450), (560, 240), (700, 380), (860, 300), (1040, 430)]
    near = [(150, 500), (340, 540), (520, 440), (700, 520), (900, 450), (1090, 530)]
    trees = [(110, 590, 190), (200, 600, 140), (40, 610, 150), (980, 600, 160), (1070, 590, 200), (1150, 610, 130)]
    rows = []
    for y in range(h):
        row = bytearray(b"\0")
        for x in range(w):
            g = 60 + 160 * min(1, y / 520)
            if (x - 840) ** 2 + (y - 150) ** 2 < 55 ** 2:
                g = 250
            if y > ridge(x, 470, far):
                g = 146
            if y > ridge(x, 540, near):
                g = 92
            if y >= 560:
                g = 186 - 130 * (y - 560) / 240 + 14 * math.sin(y / 5 + math.sin(x / 90))
            for tx, b, t in trees:
                if abs(x - tx) < 5 and b - 20 < y < b + 12:
                    g = 24
                for i in range(5):
                    top, half = b - t + i * t / 6, t * (0.1 + i * 0.07)
                    if top <= y <= top + t / 3 and abs(x - tx) <= half * (y - top) / (t / 3):
                        g = 24
            row.append(max(0, min(255, int(g))))
        rows.append(bytes(row))
    def chunk(k, d):
        return struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 0, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b""))


NONE = {"none": True}
KIT = {"type": "kit", "w": 260, "d": 160, "h": 220, "rows": 3, "cols": 2, "cells": "ddldlo", "top": "none", "base": "plinth"}
LAY = {"type": "kitflat", "w": 240, "d": 170, "h": 130, "flatCols": 3, "flatRows": 2, "flatFill": "1.1:t2x2 3.2:c", "wallsOff": "v1.2", "flatUnder": 60, "rows": 1, "cols": 2, "cells": "dd"}
PROFILE = '<svg xmlns="http://www.w3.org/2000/svg" width="54mm" height="13mm" viewBox="0 0 58 13" preserveAspectRatio="none"><path fill="none" stroke="black" d="M0 13 V0 H14 L20 4 H32 C36 4 36 7 40 7 H48 C54 7 58 9 58 13 Z"/></svg>'


def gen(key, w, x, y, **s):
    return {"gen": key, "w": w, "x": x, "y": y, "set": s}


def mode(m):
    return {"mode": m}


def scenes(lang):
    """scene → (steps, environment)"""
    name = "Werkstatt" if lang == "de" else "Workshop"
    mill = [mode("mill"), gen("gear", 110, 25, 95), gen("slotOrnament", 110, 160, 120)]
    sim = [mode("mill"), gen("gear", 110, 25, 95), gen("vent", 110, 160, 95), NONE]
    laser = [mode("laser"), gen("nameGen", 240, 30, 195, text=name), gen("mandala", 150, 75, 15)]
    return {
        "design": (mill, {}),
        "simulation": (sim, {"CNC_NATIVE_SHOW": "sim.iso", "CNC_NATIVE_TIME": "96%", "CNC_NATIVE_SHOT_AFTER": "3"}),
        "laser": (laser, {}),
        "plasma": ([mode("plasma"), gen("gear", 130, 20, 85), gen("vent", 120, 160, 90)], {}),
        "wiring": ([{"wiring": {"board": "mks-dlc32-v21"}}], {}),
        "max": ([{"wiring": {"board": "mks-dlc32-max"}}], {}),
        "external": ([{"wiring": {"board": "mks-dlc32-max", "comp": "extdrv"}}], {}),
        "engrave": ([mode("laser"), {"image": f"{TMP}/landscape.png"}], {"CNC_NATIVE_SHOT_AFTER": "4"}),
        "material": (laser + [NONE, {"material": "slate"}], {}),
        "tools": (mill + [{"menu": "edit"}], {}),
        "beds": ([mode("laser"), gen("mandala", 130, 25, 85), gen("gear", 110, 165, 95),
                  {"bed": "mill"}, gen("boxgen", 240, 20, 20), {"bed": "plotter"}, gen("nameGen", 240, 30, 120, text=name), {"bed": 1}, NONE], {}),
        "design3d": (sim, {"CNC_NATIVE_SHOW": "d3"}),
        "lathe": ([mode("lathe"), {"tool": "add_shapes", "args": {"shapes": [{"type": "svg", "svg": PROFILE}]}}, NONE, {"lathe": 0.72}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "nodes": ([mode("laser"), {"nodes": "mandalaSet"}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "box": ([mode("laser"), {"open": "boxgen", "set": {"type": "chest"}, "view3d": True, "opened": True}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "cabinet": ([mode("laser"), {"open": "boxgen", "set": KIT, "view3d": True, "opened": True, "mat": "oak"}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "standee": ([mode("laser"), {"open": "standee", "view3d": True}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "ornament": ([mode("laser"), {"open": "layerOrnament", "view3d": True, "turn": [-0.3, 1.15]}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "manual": (mill + [NONE, {"manual": "boxkit"}], {}),
        "warp": ([mode("mill"), {"tool": "add_shapes", "args": {"shapes": [{"type": "text", "text": name, "x": 60, "y": 120, "height": 45, "bold": True}]}},
                  {"open": "warp", "set": {"kind": "arc", "angle": 150}}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "picker": ([mode("laser"), {"picker": "gens"}], {"CNC_NATIVE_SHOT_AFTER": "9"}),
        "marble": ([mode("laser"), {"open": "marbleRun", "view3d": True, "mat": "beech"}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "kitlay": ([mode("laser"), {"open": "boxgen", "set": LAY, "view3d": True, "opened": True, "mat": "beech"}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "loco": ([mode("laser"), {"open": "vehicle", "set": {"kind": "loco", "wheel": "spokes", "l": 210, "w": 56}, "view3d": True, "mat": "beech"}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "village": ([mode("laser"), {"open": "villageHouse", "set": {"kind": "timber"}, "view3d": True}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "arch": ([mode("laser"), {"open": "candleArch", "set": {"hang": "star"}, "view3d": True}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "elephant": ([mode("laser"), {"open": "animals", "view3d": True}], {"CNC_NATIVE_SHOT_AFTER": "3"}),
        "section": (sim[:3] + [{"cut": [False, 0.42]}, NONE], {"CNC_NATIVE_SHOW": "sim.iso", "CNC_NATIVE_TIME": "100%", "CNC_NATIVE_SHOT_AFTER": "3"}),
        "touch": (sim, {"CNC_NATIVE_SHOW": "touch"}),
    }


# pictures of single generators: name → (generator, settings, more for the scene). The website shows them cut to the 3D view
GALLERY = {
    "boxgen": ("boxgen", {"type": "hingetop"}, {"opened": True}), "chest": ("boxgen", {"type": "chest"}, {"opened": True, "mat": "walnut"}),
    "cabinet": ("boxgen", KIT, {"opened": True, "mat": "oak"}), "standee": ("standee", {}, {}),
    "layerornament": ("layerOrnament", {}, {"turn": [-0.3, 1.15]}), "ornament": ("ornament", {"text": "Emma"}, {"mat": "beech"}),
    "slotornament": ("slotOrnament", {}, {"mat": "acrylWhite"}), "shadowbox": ("shadowBox", {}, {}), "birdhouse": ("birdhouse", {}, {"mat": "beech"}),
    "frame": ("frame", {}, {"mat": "walnut"}), "namegen": ("nameGen", {"text": "Lukas"}, {"mat": "walnut"}), "birth": ("birth", {}, {}),
    "family": ("family", {}, {"mat": "oak"}), "wordtiles": ("wordTiles", {}, {}), "wordart": ("wordArt", {}, {"mat": "walnut"}), "lettertopper": ("letterTopper", {}, {"mat": "acrylRed"}),
    "mandala": ("mandala", {}, {"mat": "walnut"}), "candyholder": ("candyHolder", {}, {"mat": "cardboard"}), "shapebox": ("shapeBox", {}, {"mat": "beech"}),
    "foldbox": ("foldBox", {}, {"mat": "cardboard"}), "gear": ("gear", {}, {}),
    "hinge": ("hinge", {}, {}), "joint": ("joint", {}, {"mat": "oak"}), "wingribs": ("wingRibs", {"second": True, "n": 7}, {}), "scale": ("scale", {}, {"mat": "brass"}), "vent": ("vent", {}, {"mat": "stainless"}),
    "puzzle": ("puzzle", {}, {}), "qrcode": ("qrCode", {}, {"mat": "laminate"}), "keychain": ("keychain", {"text": "Mia"}, {"mat": "leather"}),
    "phonestand": ("phoneStand", {"text": "Emma"}, {"mat": "walnut"}), "letterstencil": ("letterStencil", {}, {"mat": "acrylWhite"}), "perpcal": ("perpCal", {"text": "2027"}, {"mat": "beech"}),
    "lamp": ("lamp", {}, {}), "gameboard": ("gameBoard", {}, {"mat": "beech"}), "coatrack": ("coatRack", {"text": "Emma"}, {"mat": "oak"}), "tray": ("tray", {"text": "Espresso"}, {"mat": "walnut"}), "gardenhouse": ("gardenHouse", {}, {}),
    "wallclock": ("wallClock", {}, {"mat": "oak"}), "coasters": ("coasters", {"theme": "sea"}, {"mat": "walnut"}), "growthchart": ("growthChart", {}, {}), "stool": ("stool", {}, {"mat": "beech"}), "gardenstake": ("gardenStake", {}, {}), "firebasket": ("fireBasket", {}, {"mat": "steel"}),
    "tierstand": ("tierStand", {}, {"mat": "beech"}), "tealight": ("teaLight", {}, {}), "bookends": ("bookEnds", {}, {"mat": "oak"}), "winerack": ("wineRack", {"text": "Vino"}, {"mat": "walnut"}),
    "penholder": ("penHolder", {}, {"mat": "beech"}), "cableholder": ("cableHolder", {"text": "Office"}, {"mat": "oak"}), "plantstand": ("plantStand", {}, {"mat": "walnut"}), "marblerun": ("marbleRun", {}, {}),
    "bitholder": ("bitHolder", {"text": "CNC"}, {"mat": "beech"}), "dicetower": ("diceTower", {}, {}), "placecard": ("placeCard", {"names": "Emma, Max, Mia, Paul", "theme": "love"}, {}), "windspinner": ("windSpinner", {"kind": "bend"}, {"mat": "stainless"}),
    "moneybox": ("moneyBox", {"text": "Paris"}, {"mat": "beech"}), "headphonestand": ("headphoneStand", {"body": "head", "theme": "love"}, {"mat": "walnut"}), "medalhanger": ("medalHanger", {"text": "Marathon"}, {"mat": "oak"}), "napkinholder": ("napkinHolder", {}, {"mat": "beech"}),
    "laptopstand": ("laptopStand", {}, {"mat": "oak"}), "eggstand": ("eggStand", {"kind": "hen"}, {"mat": "beech"}), "loom": ("loom", {}, {"mat": "beech"}), "adventcal": ("adventCal", {}, {}), "animals": ("animals", {}, {}),
    "vehicle": ("vehicle", {"kind": "loco", "wheel": "spokes", "l": 210, "w": 56}, {"mat": "beech"}), "jewelstand": ("jewelStand", {}, {"mat": "beech"}), "rollholder": ("rollHolder", {}, {}), "braingame": ("brainGame", {}, {}),
    "villagehouse": ("villageHouse", {"kind": "timber"}, {}), "petbowl": ("petBowl", {"text": "Mimi"}, {"mat": "beech"}), "cutboard": ("cutBoard", {"shape": "paddle", "d": 200, "hang": 12, "names": "Emma"}, {"mat": "walnut"}),
    "cleat": ("cleat", {"n": 5, "second": True}, {"mat": "beech"}), "shopgauge": ("shopGauge", {}, {"mat": "beech"}), "easel": ("easel", {"text": "Emma"}, {"mat": "oak"}), "spintop": ("spinTop", {}, {"mat": "beech"}), "fourrow": ("fourRow", {}, {}),
    "candlearch": ("candleArch", {"hang": "star"}, {}), "mobile": ("mobile", {"text": "Emma"}, {}), "trellis": ("trellis", {"kind": "wall"}, {"mat": "oak"}), "clampkit": ("clampKit", {}, {"mat": "beech"}),
    "pegwall": ("pegWall", {}, {"mat": "beech"}), "ledsign": ("ledSign", {"text": "Hello"}, {}), "onesign": ("oneSign", {}, {}), "gatefill": ("gateFill", {}, {}), "metalpart": ("metalPart", {}, {}), "tubecut": ("tubeCut", {}, {}), "ringart": ("ringArt", {}, {}), "soundart": ("soundArt", {"style": "circle", "h": 160, "n": 90}, {"mat": "walnut"}),
    "slatwall": ("slatWall", {"pattern": "dunes", "n": 30}, {"mat": "oak"}),
    "label": ("label", {"text": "CNC 1"}, {"mat": "acrylBlack"}),
}


def shot(lang, name, steps, env, folder=None):
    home = f"{TMP}/{lang}-{name}"
    os.makedirs(home)
    png, scene, sett = f"{OUT}/{folder or lang}/{name}.png", f"{home}/scene.json", f"{home}/settings.json"
    os.makedirs(os.path.dirname(png), exist_ok=True)
    if os.path.exists(png):
        os.remove(png)
    with open(scene, "w") as f:
        json.dump(steps, f)
    data = {"cnc_craft_language": lang, "cnc_craft_theme": "dark", "cnc_craft_first_start_done": "1", "cnc_craft_update_settings": '{"auto":false}'}
    with open(sett, "w") as f:
        json.dump({"format": "cnc-craft-settings", "version": 1, "saved": 0, "data": data}, f)
    e = {**os.environ, "HOME": home, "CNC_CRAFT_SETTINGS": sett, "CNC_CRAFT_NATIVE_STORE": f"{home}/own.json",
         "CNC_NATIVE_SCENE": scene, "CNC_NATIVE_SHOT": png, "CNC_NATIVE_SHOT_AFTER": "2", **env}
    r = subprocess.run([APP], env=e, capture_output=True, text=True, timeout=90)
    bad = [l for l in r.stderr.splitlines() if l.startswith(("scene", "no glyph")) or "panicked" in l]
    print(lang, name, "ok" if os.path.exists(png) else "FAILED", *bad, sep="  ", flush=True)


if __name__ == "__main__":
    landscape(f"{TMP}/landscape.png")
    want = sys.argv[2:]
    if "gallery" in want or any(w in GALLERY and w not in scenes("en") for w in want):
        for name, (key, sett, more) in GALLERY.items():
            if "gallery" in want or name in want:
                shot("en", "g-" + name, [mode("mill" if key == "cutBoard" else "laser"), {"open": key, "set": sett, "view3d": True, **more}], {"CNC_NATIVE_SHOT_AFTER": "3"}, "gen")
        sys.exit()
    for lang in os.environ.get("LANGS", "de en").split():
        all_ = scenes(lang)
        for s in want or all_:
            shot(lang, s, *all_[s])
