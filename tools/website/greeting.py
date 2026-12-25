# CNC Craft – small greetings on holidays, for the website and the READMEs
#
# Everything lives here: which day has which greeting (DAYS), the texts (TEXT) and the pictures (own drawings, calculated
# below as laser paths). Only the Python standard library, because the workflow runs it on GitHub as well.
#
# Website: build.py puts html() into the two start pages and writes the pictures to docs/assets/greeting/. The browser of the
#   visitor decides by its own date, so nobody has to build the page again. Without JavaScript nothing shows.
#   Look at one on any day:  …/cnc-craft/?greeting=halloween   or by date  …/cnc-craft/?greeting=2027-03-28   (?greeting=off)
# READMEs: they cannot check a date. They can show a fixed address on the website, where a workflow changes the picture behind it
#   (GitHub keeps such pictures for ten minutes only), so nothing has to be committed on a holiday:
#   python3 tools/website/greeting.py today               prints the greeting of today, for example "christmas 2026", or "none"
#   python3 tools/website/greeting.py banners <docs>      writes readme-en.svg, readme-de.svg and now.txt for today
#   python3 tools/website/greeting.py preview <folder>    writes the banners of all greetings, to look at them
# Tests: python3 tools/website/greeting_test.py
import datetime, json, math, os, sys

# Greeting, first day, last day. Month and day as a number (1224 = 24 December), or days from Easter Sunday as "e-2".
# The first line that fits wins. A range never crosses the turn of the year.
DAYS = [
    ("newyear", 101, 106),
    ("valentine", 214, 214),
    ("easter", "e-2", "e+1"),       # Good Friday to Easter Monday
    ("halloween", 1029, 1031),
    ("christmas", 1220, 1226),
    ("yearend", 1227, 1231),
]

# {y} = this year, {n} = next year
TEXT = {
    "en": {
        "newyear": ("Happy New Year {y}!", "Here’s to many good projects."),
        "valentine": ("Happy Valentine’s Day!", "The best gifts are the ones you made yourself."),
        "easter": ("Happy Easter!", "Enjoy the days off, in the workshop or out of it."),
        "halloween": ("Happy Halloween!", "Carving a pumpkin counts as milling, too."),
        "christmas": ("Merry Christmas!", "Happy holidays and plenty of time to make things."),
        "yearend": ("See you in {n}!", "Thank you for being here in {y}."),
    },
    "de": {
        "newyear": ("Frohes neues Jahr {y}!", "Auf viele gelungene Projekte."),
        "valentine": ("Alles Liebe zum Valentinstag!", "Selbst gemacht schenkt sich am schönsten."),
        "easter": ("Frohe Ostern!", "Schöne freie Tage, ob in der Werkstatt oder draußen."),
        "halloween": ("Happy Halloween!", "Kürbis schnitzen zählt auch als Fräsen."),
        "christmas": ("Frohe Weihnachten!", "Schöne Feiertage und viel Zeit zum Selbermachen."),
        "yearend": ("Guten Rutsch!", "Danke, dass du {y} dabei warst. Bis {n}!"),
    },
}
# colour of the frame around the greeting
ACCENT = {"newyear": "#ffd166", "valentine": "#ff7aa8", "easter": "#7ee0a1", "halloween": "#ff9a3d", "christmas": "#5fd38a", "yearend": "#ffd166"}


def easter(y):
    """Easter Sunday in the Gregorian calendar (Meeus/Jones/Butcher), as a date."""
    a, b, c = y % 19, y // 100, y % 100
    d, e = b // 4, b % 4
    g = (8 * b + 13) // 25
    h = (19 * a + b - d - g + 15) % 30
    i, k = c // 4, c % 4
    m = (32 + 2 * e + 2 * i - h - k) % 7
    n = (a + 11 * h + 22 * m) // 451
    p = h + m - 7 * n + 114
    return datetime.date(y, p // 31, p % 31 + 1)


def greeting(day):
    """Name of the greeting on this date, or None."""
    def edge(v):
        if isinstance(v, str):
            e = easter(day.year) + datetime.timedelta(days=int(v[1:]))
            return e.month * 100 + e.day
        return v
    md = day.month * 100 + day.day
    for name, first, last in DAYS:
        if edge(first) <= md <= edge(last):
            return name
    return None


def text(lang, name, year):
    return [s.replace("{y}", str(year)).replace("{n}", str(year + 1)) for s in TEXT[lang][name]]


# The same calculation for the browser. greeting_test.py compares both for every single day of 130 years.
JS_DATE = """function easter(y){var a=y%19,b=y/100|0,c=y%100,h=(19*a+b-(b/4|0)-((8*b+13)/25|0)+15)%30,m=(32+2*(b%4)+2*(c/4|0)-h-c%4)%7,
p=h+m-7*((a+11*h+22*m)/451|0)+114;return new Date(y,(p/31|0)-1,p%31+1)}
function greeting(d){function edge(v){if(typeof v!="string")return v;var e=easter(d.getFullYear());e.setDate(e.getDate()+ +v.slice(1));
return(e.getMonth()+1)*100+e.getDate()}var md=(d.getMonth()+1)*100+d.getDate();
for(var i=0;i<DAYS.length;i++)if(edge(DAYS[i][1])<=md&&md<=edge(DAYS[i][2]))return DAYS[i][0];return""}"""


def html(lang, base):
    """The hidden place for the greeting and the script right behind it, so that nothing jumps while the page loads."""
    data = lambda v: json.dumps(v, ensure_ascii=False, separators=(",", ":"))
    return f'''<div class="greet" id="greet" data-nosnippet hidden><img alt="" width="84" height="84"><p><b></b><span></span></p></div>
    <script>(function(){{var DAYS={data(DAYS)},TEXT={data(TEXT[lang])},ACCENT={data(ACCENT)};
{JS_DATE}
var day=new Date(),ask=(/[?&]greeting=([a-z0-9-]+)/.exec(location.search)||[])[1]||"",iso=/^(\\d{{4}})-(\\d\\d)-(\\d\\d)$/.exec(ask);
if(iso)day=new Date(+iso[1],iso[2]-1,+iso[3]);
var name=TEXT.hasOwnProperty(ask)?ask:ask=="off"?"":greeting(day);if(!name)return;
var box=document.getElementById("greet"),y=day.getFullYear()+(ask=="newyear"&&day.getMonth()>5?1:0);function put(tag,s){{box.querySelector(tag).textContent=s.replace("{{y}}",y).replace("{{n}}",y+1)}}
put("b",TEXT[name][0]);put("span",TEXT[name][1]);box.querySelector("img").src="{base}assets/greeting/"+name+".svg";
box.style.setProperty("--greet",ACCENT[name]);box.hidden=false}})()</script>'''


# ---------------------------------------------------------------- pictures
# Each picture is a list of laser paths on a field of 120 × 120: (colour, line width, points). They are drawn one after the
# other like on the machine, once, in DRAW seconds. With "reduce motion" the finished picture shows at once. The whole drawing lies
# faintly below, like paths before the job: a browser that does not run the animation (covered window) still shows a picture.
DRAW = 2.6
SOFT, GOLD, RED, GREEN, PINK, ORANGE, BLUE = "#b9adff", "#ffd166", "#ff7a7a", "#5fd38a", "#ff7aa8", "#ff9a3d", "#6fc7ff"


def circle(cx, cy, r, n=40, start=-90, sweep=360, ry=None):
    ry = r if ry is None else ry
    return [(cx + r * math.cos(math.radians(start + sweep * i / n)), cy + ry * math.sin(math.radians(start + sweep * i / n))) for i in range(n + 1)]


def star(cx, cy, r, inner=0.45, n=5, turn=0):
    pts = [(cx + (r if i % 2 == 0 else r * inner) * math.sin(math.radians(turn) + math.pi * i / n),
            cy - (r if i % 2 == 0 else r * inner) * math.cos(math.radians(turn) + math.pi * i / n)) for i in range(2 * n)]
    return pts + pts[:1]


def inset(poly, d):
    """Closed polygon (clockwise on the screen, first point not repeated) moved inwards by d, corner by corner."""
    out, n = [], len(poly)
    for i in range(n):
        (ax, ay), (bx, by), (cx, cy) = poly[i - 1], poly[i], poly[(i + 1) % n]
        def side(x1, y1, x2, y2):
            l = math.hypot(x2 - x1, y2 - y1)
            nx, ny = -(y2 - y1) / l, (x2 - x1) / l
            return nx, ny, nx * x1 + ny * y1 + d
        a1, b1, c1 = side(ax, ay, bx, by)
        a2, b2, c2 = side(bx, by, cx, cy)
        det = a1 * b2 - a2 * b1
        out.append((bx + a1 * d, by + b1 * d) if abs(det) < 1e-9 else ((c1 * b2 - c2 * b1) / det, (a1 * c2 - a2 * c1) / det))
    return out


def closed(poly):
    return poly + poly[:1]


def hatch(poly, step):
    """Laser engraving: scan lines back and forth inside a closed polygon. One path for each area that hangs together."""
    ys = [p[1] for p in poly]
    y, runs, back = min(ys) + step / 2, [], False
    while y < max(ys):
        xs = sorted(x1 + (y - y1) * (x2 - x1) / (y2 - y1)
                    for (x1, y1), (x2, y2) in zip(poly, poly[1:] + poly[:1]) if (y1 <= y) != (y2 <= y))
        for a, b in zip(xs[::2], xs[1::2]):
            line = [(b, y), (a, y)] if back else [(a, y), (b, y)]
            for r in runs:              # continue the area above, if there is one that ended on the line before
                (px, py) = r[-1]
                if abs(py - (y - step)) < 1e-6 and a - step <= px <= b + step:
                    r.extend(line)
                    break
            else:
                runs.append(line)
        y, back = y + step, not back
    return runs


def tree():
    half = [(60, 21), (77, 45), (69, 45), (88, 70), (78, 70), (101, 98)]
    out = half + [(120 - x, y) for x, y in reversed(half[1:])]
    p = [(GREEN, 2, closed(out)), (GREEN, 1.1, closed(inset(out, 3.2)))]
    p += [(SOFT, 2, [(53, 98), (53, 109), (67, 109), (67, 98)])]
    p += [(GOLD, 2, star(60, 13, 10))]
    for y, w in ((52, 9), (77, 18)):     # garlands
        p.append((GOLD, 1.4, [(60 - w + 2 * w * i / 20, y + 4 * math.sin(math.pi * i / 20)) for i in range(21)]))
    p += [(RED, 1.8, circle(x, y, 3.4, 20)) for x, y in ((60, 66), (46, 89.5), (74, 89.5))]
    p += [(BLUE, 1.2, l) for x, y, r in ((17, 34, 7), (104, 27, 6), (107, 62, 4.5), (13, 70, 4.5)) for l in flake(x, y, r)]
    return p


def flake(x, y, r):
    return [[(x - r * math.cos(a), y - r * math.sin(a)), (x + r * math.cos(a), y + r * math.sin(a))] for a in (math.pi / 2, math.pi / 6, -math.pi / 6)]


def clock():
    """Five minutes to midnight."""
    p = [(GOLD, 2.2, circle(60, 60, 46, 72)), (GOLD, 1.1, circle(60, 60, 41, 72))]
    for h in range(12):
        a, r = math.pi * h / 6, 31 if h % 3 == 0 else 34
        p.append((SOFT, 2.4 if h % 3 == 0 else 1.4, [(60 + r * math.sin(a), 60 - r * math.cos(a)), (60 + 37.5 * math.sin(a), 60 - 37.5 * math.cos(a))]))
    for deg, l, w in ((-2.5, 19, 3.4), (-30, 28, 2.4)):
        a = math.radians(deg)
        p.append((RED, w, [(60, 60), (60 + l * math.sin(a), 60 - l * math.cos(a))]))
    p.append((RED, 2, circle(60, 60, 3, 20)))
    p += [(GOLD, 1.3, star(x, y, r, 0.35, 4)) for x, y, r in ((106, 17, 9), (13, 22, 7), (109, 99, 6), (15, 103, 8))]
    return p


def fireworks():
    p = []
    for cx, cy, r, n, col, dot in ((64, 41, 33, 16, GOLD, RED), (27, 78, 20, 12, PINK, GOLD), (95, 85, 18, 12, BLUE, GOLD)):
        p.append((SOFT, 1.1, [(60 + (cx - 60) * t * t, 116 - (116 - cy - 0.32 * r) * t) for t in [i / 12 for i in range(13)]]))
        for i in range(n):
            a, far = 2 * math.pi * i / n, r if i % 2 == 0 else r * 0.7
            d = (math.sin(a), -math.cos(a))
            p.append((col, 1.8 if i % 2 == 0 else 1.2, [(cx + d[0] * r * 0.3, cy + d[1] * r * 0.3), (cx + d[0] * far * 0.86, cy + d[1] * far * 0.86)]))
            if i % 2 == 0:
                p.append((dot, 1.6, circle(cx + d[0] * r, cy + d[1] * r, 1.3, 8)))
    return p


def heart():
    """Outline with offset paths inside, like a pocket that is being milled."""
    r, cx, cy = 28, 60, 63               # a square on its corner with a half circle on both upper sides
    q, p = r / math.sqrt(2), []
    arc = lambda x, y, rad, a, b, n: [(x + rad * math.cos(math.radians(a + (b - a) * i / n)), y + rad * math.sin(math.radians(a + (b - a) * i / n))) for i in range(n + 1)]
    for k, (col, w) in enumerate([(PINK, 2.4), (SOFT, 1.1), (PINK, 1.1), (SOFT, 1.1), (PINK, 1.1)]):
        d = 4.6 * k
        half = arc(cx, cy - 2 * q, d, 90, 45, 8) if d else []       # around the notch, around the half circle, down to the tip
        half += arc(cx + q, cy - q, r - d, -135, 45, 30) + [(cx, cy + (r - d) * math.sqrt(2))]
        p.append((col, w, half + [(2 * cx - x, y) for x, y in reversed(half[:-1])]))
    p += [(GOLD, 1.3, star(x, y, s, 0.35, 4)) for x, y, s in ((106, 96, 8), (15, 92, 6), (60, 12, 5))]
    return p


def egg():
    cx, cy, w, h = 60, 60, 35, 46
    wide = lambda y: w * math.sqrt(max(0, 1 - ((y - cy) / h) ** 2)) * (1 + 0.16 * (y - cy) / h)      # half width at this height
    side = [cy - h * math.cos(math.pi * i / 40) for i in range(41)]
    out = [(cx + wide(y), y) for y in side] + [(cx - wide(y), y) for y in reversed(side)][1:]
    p = [(GREEN, 2.4, out)]
    line = lambda y: (cx - wide(y) + 2.5, cx + wide(y) - 2.5)
    for y in (39, 52, 74, 87):
        a, b = line(y)
        p.append((SOFT, 1.4, [(a, y), (b, y)]))
    for y0, y1 in ((42, 49), (77, 84)):  # zigzag, as wide as the narrower one of its two edges
        a, b = max(line(y0)[0], line(y1)[0]) + 1, min(line(y0)[1], line(y1)[1]) - 1
        p.append((GOLD, 1.8, [(a + (b - a) * i / 14, y0 if i % 2 else y1) for i in range(15)]))
    for k in range(-2, 3):               # flowers in the middle band
        x = cx + 13 * k
        p.append((PINK, 1.5, [(x + (3.6 + 1.7 * math.cos(5 * a)) * math.sin(a), 63 - (3.6 + 1.7 * math.cos(5 * a)) * math.cos(a)) for a in [2 * math.pi * i / 40 for i in range(41)]]))
    p += [(BLUE, 1.4, circle(cx + 9 * k, 30 + 1.2 * abs(k), 2.1, 14)) for k in (-1.5, -0.5, 0.5, 1.5)]
    p += [(BLUE, 1.4, circle(cx + 9 * k, 95 - 0.8 * abs(k), 2.1, 14)) for k in (-1.5, -0.5, 0.5, 1.5)]
    # grass on both sides
    for x, tip, y in ((21, 12, 84), (26, 23, 76), (31, 34, 90), (99, 108, 84), (94, 97, 76), (89, 86, 90)):
        p.append((GREEN, 1.6, [(x + (tip - x) * (i / 10) ** 2, 112 - (112 - y) * i / 10) for i in range(11)]))
    p.append((SOFT, 1.6, [(12, 112), (108, 112)]))
    return p


def pumpkin():
    lobes = [(60, 21, 34), (41, 21, 32), (79, 21, 32), (28, 18, 27), (92, 18, 27)]      # middle, half width, half height
    cy = 70
    far = lambda x: max([h * math.sqrt(1 - ((x - c) / w) ** 2) for c, w, h in lobes if abs(x - c) < w] or [0])
    xs = [60 - 50 * math.cos(math.pi * i / 60) for i in range(61)]
    out = [(x, cy - far(x)) for x in xs] + [(x, cy + far(x)) for x in reversed(xs)][1:]
    p = [(ORANGE, 2.4, out)]
    for c, w, h in lobes[1:]:            # ribs: the outer side of each lobe, where no other one covers it
        s = 1 if c < 60 else -1
        rib = [(c + s * w * math.cos(a), cy + h * math.sin(a)) for a in [math.radians(-62 + 124 * i / 24) for i in range(25)]]
        p += [(ORANGE, 1.1, rib[:5]), (ORANGE, 1.1, rib[-4:])]
    p.append((GREEN, 2, [(54, 37), (56, 28), (52, 19), (60, 16), (64, 27), (67, 37)]))
    p.append((GREEN, 1.5, [(66 + 3.1 * t + 4 * math.sin(t * 1.9), 29 - 4 * math.cos(t * 1.9) + 0.5 * t) for t in [i / 6 for i in range(38)]]))
    eye = [(35, 66), (45, 52), (53, 67)]
    nose = [(60, 66), (65, 74), (55, 74)]
    mouth = [(28, 77), (38, 82), (42, 78), (48, 85), (56, 86), (60, 80), (64, 86), (72, 85), (78, 78), (82, 82), (92, 77),
             (84, 91), (75, 97), (71, 91), (66, 99), (54, 99), (49, 92), (45, 97), (36, 91)]
    for shape in (eye, [(120 - x, y) for x, y in reversed(eye)], nose, mouth):
        p.append((GOLD, 1.6, closed(shape)))
        p += [(GOLD, 0.9, r) for r in hatch(shape, 2.1)]
    return p


MOTIF = {"newyear": fireworks, "valentine": heart, "easter": egg, "halloween": pumpkin, "christmas": tree, "yearend": clock}
STYLE = (".m{fill:none;stroke-linecap:round;stroke-linejoin:round}.a{animation:d .3s linear backwards}"
         "@keyframes d{from{stroke-dasharray:1 1.1;stroke-dashoffset:1.05}to{stroke-dasharray:1 1.1;stroke-dashoffset:0}}"
         "@media (prefers-reduced-motion:reduce){.a{animation:none}.spot{display:none}}")


def paths(name):
    """The drawing as SVG elements. The spot of the laser runs along every path while it is being drawn."""
    todo, faint = MOTIF[name](), []
    size = lambda pts: sum(math.dist(a, b) for a, b in zip(pts, pts[1:]))
    total, now, out, spot = sum(size(p) + 6 for _, _, p in todo), 0.2, [], []
    num = lambda v: f"{v:.1f}".rstrip("0").rstrip(".")
    for i, (col, w, pts) in enumerate(todo):
        dur = DRAW * (size(pts) + 6) / total
        d = "M" + "L".join(f"{num(x)} {num(y)}" for x, y in pts)
        faint.append(f'<path id="p{i}" pathLength="1" stroke="{col}" stroke-width="{w}" d="{d}"/>')
        out.append(f'<use href="#p{i}" class="a" style="animation-delay:{now:.3f}s;animation-duration:{dur:.3f}s"/>')
        spot.append(f'<animateMotion begin="{now:.3f}s" dur="{dur:.3f}s"><mpath href="#p{i}"/></animateMotion>')
        now += dur
    return '<g class="m"><g opacity=".3">' + "\n".join(faint) + "</g>\n" + "\n".join(out) + (f'</g>\n<g class="spot" opacity="0"><circle r="5" fill="#fff" opacity=".25"/><circle r="1.9" fill="#fff"/>{"".join(spot)}'
                             f'<set attributeName="opacity" to="1" begin=".2s" dur="{DRAW}s"/></g>')


def motif_svg(name):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120" width="120" height="120"><style>{STYLE}</style>\n{paths(name)}\n</svg>\n'


# Nothing to say today: a picture of one transparent pixel, so the README looks as if there were none.
EMPTY = '<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>\n'


def banner_svg(lang, name, year):
    """The greeting for the README: a dark plate of its own, so it fits the light and the dark GitHub page."""
    if not name:
        return EMPTY
    esc = lambda s: s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    head, sub = map(esc, text(lang, name, year))
    grid = "".join(f"M{x} 0V150" for x in range(30, 800, 30)) + "".join(f"M0 {y}H800" for y in range(30, 150, 30))
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -12 800 162" width="800" height="162" role="img" aria-label="{head} {sub}">
<style>{STYLE}.t{{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,"Helvetica Neue",Arial,sans-serif}}</style>
<defs><radialGradient id="g" cx=".75" cy="0" r=".9"><stop offset="0" stop-color="#2a1f5c"/><stop offset="1" stop-color="#111019"/></radialGradient>
<clipPath id="c"><rect x="1" y="1" width="798" height="148" rx="14"/></clipPath></defs>
<g clip-path="url(#c)"><rect width="800" height="150" fill="url(#g)"/><path d="{grid}" stroke="#8b6cff" stroke-opacity=".09"/></g>
<rect x="1" y="1" width="798" height="148" rx="14" fill="none" stroke="{ACCENT[name]}" stroke-opacity=".55" stroke-width="1.5"/>
<g transform="translate(26 15)">
{paths(name)}
</g>
<text class="t" x="176" y="74" font-size="38" font-weight="800" letter-spacing="-.5" fill="#ecebf5">{head}</text>
<text class="t" x="177" y="108" font-size="21" fill="#a9a4c8">{sub}</text>
</svg>
'''


def write(path, s):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(s)


def write_motifs(docs):
    for name in MOTIF:
        write(f"{docs}/assets/greeting/{name}.svg", motif_svg(name))


def today():
    """Today in Germany: the workflow runs shortly after midnight there."""
    try:
        from zoneinfo import ZoneInfo
        return datetime.datetime.now(ZoneInfo("Europe/Berlin")).date()
    except Exception:
        return datetime.date.today()


def state(day):
    name = greeting(day)
    return f"{name} {day.year}" if name else "none"


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what == "today":
        print(state(today()))
    elif what == "banners":
        day = today()
        for lang in TEXT:
            write(f"{sys.argv[2]}/assets/greeting/readme-{lang}.svg", banner_svg(lang, greeting(day), day.year))
        write(f"{sys.argv[2]}/assets/greeting/now.txt", state(day) + "\n")
        print(state(day))
    elif what == "preview":
        for lang in TEXT:
            for name in MOTIF:
                write(f"{sys.argv[2]}/{name}-{lang}.svg", banner_svg(lang, name, today().year + (name == "newyear" and today().month > 6)))
            write(f"{sys.argv[2]}/none-{lang}.svg", EMPTY)
    else:
        sys.exit("greeting.py today | banners <docs> | preview <folder>")
