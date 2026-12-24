#!/usr/bin/env python3
"""Pictures of the program's windows, to compare the look on different systems and screen sizes.

    python3 tools/look.py <program> <folder> [width x height …]

Starts the program once per picture with fresh settings, opens a window in it (CNC_NATIVE_SCENE / CNC_NATIVE_SHOW),
saves the picture and quits. Nothing is connected and no own settings are read or changed.
"""
import json, os, subprocess, sys, tempfile

DRAW = [{"mode": "mill"}, {"gen": "gear", "w": 70, "x": 20, "y": 120}, {"gen": "ornament", "w": 60, "x": 120, "y": 120}]
LOOK = {
    "main": (DRAW, None),
    "generators": ([{"picker": "gens"}], None),
    "box": ([{"open": "boxgen"}], None),
    "cost": (DRAW + [{"window": "cost"}], None),
    "simulation": (DRAW, "round.sim"),
    "library": (DRAW, "lib"),
    "program": (DRAW, "setup.prog"),
    "wiring": (DRAW, "setup.wiring"),
}


def picture(app, name, steps, show, size, out):
    home = tempfile.mkdtemp(prefix="look-")
    at = lambda f: os.path.join(home, f)
    data = {"cnc_craft_language": "en", "cnc_craft_theme": "dark", "cnc_craft_first_start_done": "1", "cnc_craft_update_settings": '{"auto":false}'}
    with open(at("settings.json"), "w") as f:
        json.dump({"format": "cnc-craft-settings", "version": 1, "saved": 0, "data": data}, f)
    with open(at("scene.json"), "w") as f:
        json.dump(steps, f)
    # a home of its own on every system, so that nothing of the user is read or written
    own = {k: home for k in ("HOME", "APPDATA", "LOCALAPPDATA", "XDG_DATA_HOME", "XDG_CONFIG_HOME")}
    env = {**os.environ, **own, "CNC_CRAFT_SETTINGS": at("settings.json"), "CNC_CRAFT_NATIVE_STORE": at("own.json"), "CNC_NATIVE_SCENE": at("scene.json"),
           "CNC_NATIVE_SHOT": out, "CNC_NATIVE_SHOT_AFTER": "4", "CNC_NATIVE_SIZE": size}
    if show:
        env["CNC_NATIVE_SHOW"] = show
    try:
        r = subprocess.run([app], env=env, capture_output=True, text=True, errors="replace", timeout=90)
        said = r.stderr.strip()
    except subprocess.TimeoutExpired as e:
        said = f"no picture after 90 s {(e.stderr or b'')[-500:]}"
    ok = os.path.exists(out)
    print(("ok     " if ok else "FAILED ") + f"{name} {size} {said[-600:]}", flush=True)
    return ok


def main():
    app, folder, sizes = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), sys.argv[3:] or ["1440x900"]
    os.makedirs(folder, exist_ok=True)
    good = [picture(app, n, *LOOK[n], s, os.path.join(folder, f"{n}-{s}.png")) for s in sizes for n in LOOK]
    sys.exit(0 if all(good) else 1)


if __name__ == "__main__":
    main()
