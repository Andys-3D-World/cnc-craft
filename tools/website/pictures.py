# CNC Craft – turns the raw screenshots of tools/website/screens.sh into all pictures of the README and the website
# Usage:  python3 tools/website/pictures.py <dir with de/ and en/ from screens.sh>
# Writes docs/screenshots/ (PNG, 1800 wide), docs/assets/img/<de|en>/ (WebP in three sizes), docs/assets/img/new/ (cut-outs
# for "New in …") and docs/assets/og-*.png (preview picture for links). Needs only Google Chrome (macOS), without a window.
import base64, json, os, re, subprocess, sys, tempfile

SRC = os.path.abspath(sys.argv[1])
ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
# scene in screens.js → file name (German, English)
NAMES = {
    "design": ("01-design-fraese", "01-design-router"), "simulation": ("02-simulation", "02-simulation"),
    "laser": ("03-laser", "03-laser"), "plasma": ("04-plasma", "04-plasma"), "wiring": ("05-anschluesse", "05-wiring"),
    "max": ("06-mks-max", "06-mks-max"), "external": ("07-extern", "07-external-drivers"),
    "engrave": ("08-bildgravur", "08-image-engraving"), "material": ("09-materialansicht", "09-material-view"),
    "tools": ("10-formen", "10-shape-tools"), "beds": ("11-betten", "11-beds"), "design3d": ("12-entwurf-3d", "12-design-3d"),
    "lathe": ("13-drehbank", "13-lathe"), "nodes": ("14-knoten", "14-node-graph"),
}
# cut-outs for "New in …": scene, name (with -de/-en if there is text in it), x, y, width in the 3600 x 2250 picture
CUTS = [("simulation", "sim-mill", 0, 234, 2718, False), ("design3d", "design-3d", 360, 540, 2232, False),
        ("lathe", "lathe", 1584, 537, 925, False), ("nodes", "nodes", 684, 468, 2052, True), ("beds", "beds", 108, 468, 2628, True)]
OG = {
    "en": ("Laser · CNC · Plasma", "Design, CAM & machine control<br>in one free app", ["Free & open source", "macOS · Windows · Linux"]),
    "de": ("Laser · CNC · Plasma", "Design, CAM & Steuerung<br>in einem kostenlosen Programm", ["Kostenlos & Open Source", "macOS · Windows · Linux"]),
}
tmp = tempfile.mkdtemp(prefix="cnc-pictures-")


def chrome(html, *args):
    page = os.path.join(tmp, "page.html")
    open(page, "w", encoding="utf-8").write(html)
    r = subprocess.run([CHROME, "--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars", "--allow-file-access-from-files",
                        "--user-data-dir=" + os.path.join(tmp, "profile"), *args, "file://" + page], capture_output=True, timeout=120)
    return r.stdout.decode("utf-8", "replace")


def convert(png, jobs):
    """jobs: [(file, mime, quality, x, y, w, h, out width, out height)] – cut out and scale down in steps, so it stays sharp"""
    js = """<!doctype html><img id=i src="file://%s"><pre id=o></pre><script>
onload=()=>{const out=[];for(const [f,m,q,x,y,w,h,W,H] of %s){let c=document.createElement('canvas');c.width=w;c.height=h;
c.getContext('2d').drawImage(i,x,y,w,h,0,0,w,h);while(c.width>W){const n=Math.max(W,Math.ceil(c.width/2)),d=document.createElement('canvas');
d.width=n;d.height=n===W?H:Math.round(c.height*n/c.width);const g=d.getContext('2d');g.imageSmoothingQuality='high';
g.drawImage(c,0,0,d.width,d.height);c=d;}out.push(c.toDataURL(m,q));}o.textContent=out.join('|');}</script>""" % (png, json.dumps(jobs))
    data = re.search(r"<pre id=\"o\">(.*?)</pre>", chrome(js, "--dump-dom"), re.S).group(1).split("|")
    for job, url in zip(jobs, data):
        assert url.startswith("data:" + job[1]), (png, url[:40])
        os.makedirs(os.path.dirname(job[0]), exist_ok=True)
        open(job[0], "wb").write(base64.b64decode(url.split(",", 1)[1]))


for k, lang in enumerate(("de", "en")):
    for scene, names in NAMES.items():
        raw, n = f"{SRC}/{lang}/{scene}.png", names[k]
        shots = f"{ROOT}/docs/screenshots/" + ("en/" if lang == "en" else "")
        jobs = [(f"{shots}{n}.png", "image/png", 1, 0, 0, 3600, 2250, 1800, 1125)]
        jobs += [(f"{ROOT}/docs/assets/img/{lang}/{n}-{w}.webp", "image/webp", 0.82, 0, 0, 3600, 2250, w, w * 5 // 8) for w in (480, 960, 1800)]
        for s, f, x, y, w, text in CUTS:
            if s == scene and (text or lang == "en"):
                jobs.append((f"{ROOT}/docs/assets/img/new/{f}{'-' + lang if text else ''}.jpg", "image/jpeg", 0.85, x, y, w, round(w * 420 / 640), 640, 420))
        convert(raw, jobs)
        print(lang, n)
    sub, text, chips = OG[lang]
    html = f"""<!doctype html><meta charset=utf-8><style>
*{{margin:0;box-sizing:border-box}}body{{width:1280px;height:640px;overflow:hidden;position:relative;color:#fff;font-family:"Avenir Next",sans-serif;
background:radial-gradient(900px 600px at 100% 100%,#2a1d52,transparent),linear-gradient(#ffffff08 1px,transparent 1px) 0 0/40px 40px,linear-gradient(90deg,#ffffff08 1px,transparent 1px) 0 0/40px 40px,#111019}}
.l{{position:absolute;left:62px;top:62px;width:620px;font-weight:600}}.b{{display:flex;align-items:center;gap:26px;font-size:72px;font-weight:700}}.b img{{width:84px;border-radius:18px}}
b,.s{{color:#8b6cff}}.s{{font-size:40px;margin-top:36px}}.t{{font-size:35px;line-height:1.32;margin-top:22px}}.c{{display:flex;gap:12px;margin-top:44px}}
.c span{{background:#33285f;border-radius:30px;padding:10px 20px;font-size:21px}}.p{{margin-top:30px;font-size:21px;color:#b9b1dd}}
.r{{position:absolute;border-radius:14px;border:2px solid #4b4470;box-shadow:0 20px 50px #000a}}</style>
<img class=r style="width:760px;left:780px;top:52px" src="file://{ROOT}/docs/screenshots/{'en/' if lang == 'en' else ''}{NAMES['simulation'][k]}.png">
<img class=r style="width:640px;left:690px;top:300px" src="file://{ROOT}/docs/screenshots/{'en/' if lang == 'en' else ''}{NAMES['design'][k]}.png">
<div class=l><div class=b><img src="file://{ROOT}/src-tauri/icons/128x128@2x.png"><span>CNC <b>Craft</b></span></div><div class=s>{sub}</div><div class=t>{text}</div>
<div class=c>{''.join(f'<span>{c}</span>' for c in chips)}</div><div class=p>GRBL · grblHAL · FluidNC · Marlin · Ruida · K40</div><div class=p>github.com/Andys-3D-World/cnc-craft</div></div>"""
    chrome(html, "--window-size=1280,640", f"--screenshot={ROOT}/docs/assets/og-{lang}.png")
