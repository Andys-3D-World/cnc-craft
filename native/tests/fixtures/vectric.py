# Builds vectric.vtdb: a tool database in the layout of Vectric's .vtdb files, filled with made-up tools only.
# Usage: python3 native/tests/fixtures/vectric.py   (small pages on purpose: inner pages and overflow pages get tested)
import os, sqlite3
P = os.path.join(os.path.dirname(os.path.abspath(__file__)), "vectric.vtdb")
if os.path.exists(P):
    os.remove(P)
c = sqlite3.connect(P)
c.execute("PRAGMA page_size=1024")
c.executescript("""
CREATE TABLE tool_tree_entry(id TEXT NOT NULL, parent_group_id TEXT, sibling_order INT NOT NULL, tool_geometry_id TEXT UNIQUE, name TEXT, notes TEXT, expanded INT, PRIMARY KEY(id));
CREATE TABLE tool_geometry(id TEXT PRIMARY KEY, name_format TEXT NOT NULL, notes TEXT, tool_type INT NOT NULL, units INT NOT NULL, diameter REAL, included_angle REAL, flat_diameter REAL,
 num_flutes INT, flute_length REAL, thread_pitch REAL, outline BLOB, tip_radius REAL, laser_watt INT, custom_attributes TEXT);
CREATE TABLE tool_cutting_data(id TEXT PRIMARY KEY, rate_units INT NOT NULL, feed_rate REAL, plunge_rate REAL, spindle_speed INT, spindle_dir INT, stepdown REAL, stepover REAL, clear_stepover REAL,
 length_units INT NOT NULL DEFAULT 0, tool_number INT, notes TEXT);
CREATE TABLE tool_entity(id TEXT, material_id TEXT, machine_id TEXT, tool_geometry_id TEXT, tool_cutting_data_id TEXT NOT NULL, PRIMARY KEY(tool_geometry_id, material_id, machine_id));
CREATE TABLE material(id TEXT PRIMARY KEY, name TEXT UNIQUE);
CREATE TABLE machine(id TEXT PRIMARY KEY, name TEXT UNIQUE);
""")
c.executemany("INSERT INTO material VALUES(?,?)", [("m1", "MDF"), ("m2", "Hard Wood")])
c.execute("INSERT INTO machine VALUES('x','My router')")
n = 0


def group(id, parent, name, order):
    c.execute("INSERT INTO tool_tree_entry VALUES(?,?,?,NULL,?,NULL,1)", (id, parent, order, name))


def tool(parent, fmt, typ, units, dia, cuts=(), name=None, angle=None, flat=None, flutes=2, length=None, tip=None, outline=None, number=None, notes=None):
    """cuts: (material, rate units, feed, plunge, rpm, step, length units)"""
    global n
    n += 1
    g = f"{{G-{n}}}"
    c.execute("INSERT INTO tool_geometry VALUES(?,?,?,?,?,?,?,?,?,?,NULL,?,?,NULL,NULL)", (g, fmt, notes, typ, units, dia, angle, flat, flutes, length, outline, tip))
    c.execute("INSERT INTO tool_tree_entry VALUES(?,?,?,?,?,NULL,0)", (f"t{n}", parent, n, g, name))
    # like the real files: the tool number sits in a set of its own without material and values
    if number:
        c.execute("INSERT INTO tool_cutting_data VALUES(?,4,NULL,NULL,NULL,NULL,NULL,NULL,NULL,1,?,NULL)", (f"n{n}", number))
        c.execute("INSERT INTO tool_entity VALUES(?,NULL,'x',?,?)", (f"en{n}", g, f"n{n}"))
    for i, (m, ru, f, p, s, z, lu) in enumerate(cuts):
        c.execute("INSERT INTO tool_cutting_data VALUES(?,?,?,?,?,NULL,?,0.1,0.1,?,NULL,NULL)", (f"c{n}-{i}", ru, f, p, s, z, lu))
        c.execute("INSERT INTO tool_entity VALUES(?,?,'x',?,?)", (f"e{n}-{i}", m, g, f"c{n}-{i}"))


group("g0", None, "Router", 0)
group("g1", "g0", "Flat", 0)
group("g2", "g0", "Shapes", 1)
group("g3", None, "Series", 5)
tool("g1", "{Tool Type} ({Diameter|0.00}{Units Short})", 1, 1, 0.25, [("m1", 4, 200, 60, 18000, 0.25, 1), ("m2", 4, 100, 30, 18000, 0.125, 1)], length=1.0, number=5)
tool("g1", "Upcut {Diameter|F} {Tool Type|U}", 1, 1, 0.25, [("m1", 4, 150, 50, 16000, 0.125, 1)])
tool("g1", "x", 1, 0, 6, [(None, 0, 25, 10, 12000, 2, 0)], name="6mm Schaftfräser", flutes=1)
tool("g2", "{Tool Type} {Diameter|F}{Units Short}", 0, 1, 0.125, [("m2", 2, 2.4, 0.8, 18000, 1, 0)])
tool("g2", "{Tool Type} ({Included Angle|0}° {Diameter|0.0}{Units Short})", 3, 0, 12.7, [("m2", 1, 1200, 400, 18000, 2, 0)], angle=60, flat=0)
tool("g2", "{Tool Type} {Side Angle|0} deg", 4, 0, 6, [("m2", 1, 900, 300, 18000, 0.5, 0)], angle=15, flat=0.2)
tool("g2", "{Tool Type} R{Tip Radius|0.00}", 5, 0, 6, [("m2", 1, 1500, 500, 18000, 1, 0)], angle=5, tip=0.5)
tool("g2", "{Tool Type} {Diameter|0.0} {Units Short}", 6, 0, 3, [("m2", 1, 600, 300, 8000, 3, 0)], angle=118)
tool("g2", "Ogee", 8, 1, 1.0, [("m2", 4, 100, 30, 18000, 0.1, 1)], outline=bytes(range(256)) * 20)
tool("g2", "{Tool Type}", 9, 0, 0.5)
tool("g2", "{Tool Type}", 12, 0, 0.2)
tool("g2", "{Tool Type}", 3, 0, 12, name="V without angle")
tool("g2", "{Tool Type} {Diameter|0} mm R{Tip Radius|0}", 2, 0, 8, tip=1.0, notes="A long remark that needs more than one page of this file. " * 60)
for i in range(120):
    tool("g3", "{Tool Type} {Diameter|0.00} mm", 1, 0, 1 + i / 20, [("m1", 1, 800 + i, 200, 18000, 0.5, 0)])
c.commit()
c.execute("VACUUM")
c.close()
print(os.path.getsize(P))
