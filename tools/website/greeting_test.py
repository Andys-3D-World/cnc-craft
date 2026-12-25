# Tests for greeting.py:  python3 tools/website/greeting_test.py   (needs node for the comparison with the browser code)
import datetime, json, os, subprocess, sys, unittest
import xml.dom.minidom
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import greeting as g

D = datetime.date


class Greeting(unittest.TestCase):
    def test_easter_sunday(self):
        # dates from the church calendar, with the earliest and the latest possible one
        for y, m, d in ((1818, 3, 22), (1943, 4, 25), (1954, 4, 18), (1981, 4, 19), (2000, 4, 23), (2008, 3, 23), (2011, 4, 24), (2024, 3, 31),
                        (2025, 4, 20), (2026, 4, 5), (2027, 3, 28), (2028, 4, 16), (2029, 4, 1), (2030, 4, 21), (2031, 4, 13), (2038, 4, 25), (2049, 4, 18)):
            self.assertEqual(g.easter(y), D(y, m, d))

    def test_turn_of_the_year(self):
        want = {D(2026, 12, 19): None, D(2026, 12, 20): "christmas", D(2026, 12, 25): "christmas", D(2026, 12, 26): "christmas",
                D(2026, 12, 27): "yearend", D(2026, 12, 31): "yearend", D(2027, 1, 1): "newyear", D(2027, 1, 6): "newyear", D(2027, 1, 7): None}
        for day, name in want.items():
            self.assertEqual(g.greeting(day), name, day)
        self.assertEqual(g.text("de", "yearend", 2026)[1], "Danke, dass du 2026 dabei warst. Bis 2027!")
        self.assertEqual(g.text("en", "yearend", 2026)[0], "See you in 2027!")
        self.assertEqual(g.text("en", "newyear", 2027)[0], "Happy New Year 2027!")

    def test_other_days(self):
        want = {D(2027, 2, 13): None, D(2027, 2, 14): "valentine", D(2027, 2, 15): None,
                D(2027, 3, 25): None, D(2027, 3, 26): "easter", D(2027, 3, 28): "easter", D(2027, 3, 29): "easter", D(2027, 3, 30): None,
                D(2029, 3, 30): "easter", D(2029, 4, 2): "easter", D(2029, 4, 3): None,       # Easter across the end of a month
                D(2027, 10, 28): None, D(2027, 10, 29): "halloween", D(2027, 10, 31): "halloween", D(2027, 11, 1): None, D(2027, 7, 1): None}
        for day, name in want.items():
            self.assertEqual(g.greeting(day), name, day)

    def test_most_days_have_none(self):
        for y in range(2026, 2060):
            days = [D(y, 1, 1) + datetime.timedelta(days=i) for i in range(365)]
            self.assertLessEqual(sum(g.greeting(d) is not None for d in days), 26)

    def test_browser_calculates_the_same(self):
        js = "var DAYS=" + json.dumps(g.DAYS) + ";" + g.JS_DATE + """
var out=[];for(var d=new Date(1970,0,1,12);d.getFullYear()<2100;d.setDate(d.getDate()+1))out.push(greeting(d));console.log(JSON.stringify(out))"""
        for zone in ("Europe/Berlin", "America/Los_Angeles", "Pacific/Auckland"):      # also where Easter falls on a change of the clock
            got = json.loads(subprocess.run(["node", "-e", js], capture_output=True, text=True, check=True, env={**os.environ, "TZ": zone}).stdout)
            day, first = D(1970, 1, 1), D(1970, 1, 1)
            self.assertEqual(len(got), (D(2100, 1, 1) - first).days)
            for i, name in enumerate(got):
                day = first + datetime.timedelta(days=i)
                self.assertEqual(name or None, g.greeting(day), (zone, day))

    def test_texts_and_pictures_are_complete(self):
        names = {n for n, _, _ in g.DAYS}
        self.assertEqual(names, set(g.MOTIF))
        self.assertEqual(names, set(g.ACCENT))
        for lang in g.TEXT:
            self.assertEqual(names, set(g.TEXT[lang]))
            for n in names:
                xml.dom.minidom.parseString(g.banner_svg(lang, n, 2026))
        for n in names:
            svg = g.motif_svg(n)
            xml.dom.minidom.parseString(svg)
            self.assertLess(len(svg), 30000, n)
            self.assertNotIn("http", svg.replace("http://www.w3.org/2000/svg", ""))       # nothing loaded from elsewhere
            for _, _, pts in g.MOTIF[n]():
                self.assertTrue(all(0 <= x <= 120 and 0 <= y <= 120 for x, y in pts), (n, pts))
        self.assertEqual(g.banner_svg("en", None, 2026), g.EMPTY)


if __name__ == "__main__":
    unittest.main()
