# CNC Craft – licence texts of all libraries built into the app
# Usage:  python3 tools/licenses/generate.py        (from the repository root, needs cargo)
# Writes public/licenses/THIRD_PARTY_LICENSES.txt (Rust crates, grouped by identical text)
# and copies LICENSE, THIRD_PARTY_NOTICES.md next to it. The packages contain this folder, the ⓘ window shows them.
# Run it again after changing dependencies (the release workflow does this before building).
import json, os, re, shutil, subprocess, sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.path.join(ROOT, "public", "licenses")
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"]
ORIGIN = {}  # package → authors and project address
LIC_FILE = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)([-._].*)?$", re.I)


def licence_files(folder):
    """Licence/notice files directly in the package folder (sorted, readable text only)."""
    out = []
    for f in sorted(os.listdir(folder)):
        p = os.path.join(folder, f)
        if os.path.isfile(p) and LIC_FILE.match(f) and not f.endswith((".rs", ".js", ".ts", ".json", ".toml")):
            try:
                out.append((f, open(p, encoding="utf-8").read().strip()))
            except UnicodeDecodeError:
                pass
    return out


def inner_licence_files(folder, skip=()):
    """Licences of foreign parts inside a package (C sources, protocol files, tables): files in its subfolders."""
    out, no = [], {"tests", "test", "examples", "docs", "doc", "benches", "assets", "target", ".git", *skip}
    for root, dirs, files in os.walk(folder):
        dirs[:] = sorted(d for d in dirs if d.lower() not in no)
        if root == folder:
            continue
        rel = os.path.relpath(root, folder)
        every = os.path.basename(root).upper() == "LICENSES"
        for f in sorted(files):
            if (LIC_FILE.match(f) or every and f.endswith(".txt")) and not f.endswith((".rs", ".go", ".py", ".js", ".ts", ".json", ".toml")):
                try:
                    out.append((f"{rel}/{f}", open(os.path.join(root, f), encoding="utf-8").read().strip()))
                except UnicodeDecodeError:
                    pass
    return out


# Licences that fit a program under the GPL-3.0-or-later. Anything else stops this script: look at it first.
FITS = {"MIT", "MIT-0", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD", "BSL-1.0",
        "Unlicense", "CC0-1.0", "Unicode-3.0", "CDLA-Permissive-2.0", "OFL-1.1", "Ubuntu-font-1.0", "MPL-2.0", "LGPL-2.1-or-later", "GPL-3.0-only"}


def fits(spdx):
    """Is there a way through this licence expression (AND, OR, brackets) that fits the GPL-3.0-or-later?"""
    words = re.findall(r"\(|\)|[^\s()]+", re.sub(r"\s*/\s*", " OR ", spdx))

    def either():
        ok = both()
        while words and words[0] == "OR":
            words.pop(0)
            ok = both() or ok
        return ok

    def both():
        ok = one()
        while words and words[0] == "AND":
            words.pop(0)
            ok = one() and ok
        return ok

    def one():
        w = words.pop(0)
        if w == "(":
            ok = either()
            words.pop(0)
            return ok
        if words and words[0] == "WITH":
            w = f"{w} {words.pop(0)} {words.pop(0)}"
        return w in FITS

    return either()


def rust_packages():
    """All crates that end up in the app (no dev-dependencies, no build-only tools of the root), any platform."""
    pk, used = {}, set()
    for t in TARGETS:
        meta = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", t],
            cwd=os.path.join(ROOT, "native")))
        for p in meta["packages"]:
            pk[p["id"]] = p
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        # walk every system on its own: the same crate needs other crates on Windows and Linux than on a Mac
        todo, seen = [meta["resolve"]["root"]], set()
        while todo:
            i = todo.pop()
            if i in seen:
                continue
            seen.add(i)
            for d in nodes[i]["deps"]:
                if any(k["kind"] != "dev" for k in d["dep_kinds"]):
                    todo.append(d["pkg"])
        used |= seen
    res = []
    for i in used:
        p = pk[i]
        if p["name"] == "cnc-craft-native":
            continue
        folder = os.path.dirname(p["manifest_path"])
        files = licence_files(folder) + inner_licence_files(folder, ("libusb",) if p["name"] == "libusb1-sys" else ())
        # fonts built into egui: their licences lie next to them in fonts/, not in the package folder
        if p["name"] == "epaint_default_fonts":
            fonts = os.path.join(folder, "fonts")
            files += [("fonts/" + f, open(os.path.join(fonts, f), encoding="utf-8").read().strip())
                      for f in sorted(os.listdir(fonts)) if f.endswith(".txt")]
        # libusb is compiled in from the vendored sources of libusb1-sys
        if p["name"] == "libusb1-sys" and os.path.isdir(os.path.join(folder, "libusb")):
            res.append(("libusb (C library, built in by libusb1-sys)", "LGPL-2.1-or-later",
                        [("libusb/" + f, t) for f, t in licence_files(os.path.join(folder, "libusb"))]))
        name = f'{p["name"]} {p["version"]}'
        # packages without a licence file: who holds the copyright and where the project is
        who = "; ".join(re.sub(r"\s*<[^>]*>", "", a) for a in p.get("authors") or [])
        ORIGIN[name] = " – ".join(x for x in (who and "Copyright " + who, p.get("repository") or f'https://crates.io/crates/{p["name"]}') if x)
        res.append((name, p.get("license") or "see licence file", files))
    return res


def main():
    # the standard library is not in the list of cargo
    std_lib = "Rust standard library"
    ORIGIN[std_lib] = "Copyright The Rust Project contributors – https://github.com/rust-lang/rust"
    pkgs = sorted(rust_packages() + [(std_lib, "MIT OR Apache-2.0", [])], key=lambda x: x[0].lower())
    bad = [f"{n}: {s}" for n, s, _ in pkgs if not fits(s)]
    if bad:
        sys.exit("licence does not fit the GPL-3.0-or-later (or is new, see FITS):\n  " + "\n  ".join(bad))
    # same text → one block with all package names; packages without a file: listed with their SPDX licence
    groups, nofile = {}, []
    for name, spdx, files in pkgs:
        if not files:
            nofile.append((name, spdx))
            continue
        # each licence file on its own: the same text (apart from line breaks/spaces) is printed only once
        for f, t in files:
            key = re.sub(r"\s+", " ", t)
            if key not in groups:
                groups[key] = (t, [])
            groups[key][1].append(f"{name} ({spdx}) – {f}")
    # standard texts for packages that ship no licence file: take the first matching file from another package
    std = {}
    for name, spdx, files in pkgs:
        for f, t in files:
            key = ("Apache-2.0 WITH LLVM-exception" if spdx == "Apache-2.0 WITH LLVM-exception" and "LLVM Exceptions" in t else
                   "BSL-1.0" if t.startswith("Boost Software License") else
                   "Apache-2.0" if re.search(r"apache", f, re.I) else "MIT" if re.search(r"mit", f, re.I) else
                   "BSD-3-Clause" if spdx == "BSD-3-Clause" else None)
            if key and key not in std:
                std[key] = re.sub(r"(?im)^\s*copyright \(c\).*$", "Copyright (c) the authors named above", t)

    lines = [
        "CNC Craft – licences of the libraries built into this program",
        "=" * 64,
        "",
        "CNC Craft itself is licensed under the GNU General Public License v3.0 or later (LICENSE.txt).",
        "Bundled firmware, fonts and the STEP importer are listed in THIRD_PARTY_NOTICES.md.",
        "This file lists every Rust crate compiled into the program for macOS, Windows or Linux, with its licence text.",
        "The source code of every crate is at https://crates.io/crates/<name>/<version>.",
        "Where a crate offers a choice (OR), CNC Craft uses it under the licence that fits the GPL-3.0-or-later, for example",
        "self_cell under Apache-2.0 and unescaper under MIT. The other texts are printed too, because they come with the crate.",
        "Generated by tools/licenses/generate.py – do not edit by hand.",
        "",
        f"{len(pkgs)} packages.",
        "",
    ]
    for text, names in sorted(groups.values(), key=lambda g: g[1][0].lower()):
        lines += ["", "#" * 78, "Used by:"] + [f"  - {n}" for n in names] + ["", text, ""]
    if nofile:
        lines += ["", "#" * 78, "Packages without their own licence file (licence as declared by the package):"]
        lines += [f"  - {n}: {s}" + (f" – {ORIGIN[n]}" if ORIGIN.get(n) else "") for n, s in nofile]
        need = {k for _, s in nofile for k in ("MIT", "Apache-2.0 WITH LLVM-exception", "BSD-3-Clause", "BSL-1.0") if k in s}
        need |= {"Apache-2.0" for _, s in nofile if "Apache-2.0" in s.replace("Apache-2.0 WITH LLVM-exception", "")}
        for key in sorted(need):
            lines += ["", f"Standard text of the {key} licence:", "", std[key], ""]
    # the package itself only has the short notice
    if any("MPL-2.0" in s for _, s, _ in pkgs):
        mpl = open(os.path.join(ROOT, "tools", "licenses", "MPL-2.0.txt"), encoding="utf-8").read().strip()
        lines += ["", "#" * 78, "Full text of the MPL-2.0 (serialport):", "", mpl, ""]

    os.makedirs(OUT, exist_ok=True)
    open(os.path.join(OUT, "THIRD_PARTY_LICENSES.txt"), "w", encoding="utf-8").write("\n".join(lines) + "\n")
    shutil.copyfile(os.path.join(ROOT, "LICENSE"), os.path.join(OUT, "LICENSE.txt"))
    shutil.copyfile(os.path.join(ROOT, "THIRD_PARTY_NOTICES.md"), os.path.join(OUT, "THIRD_PARTY_NOTICES.md"))
    print(f"{len(pkgs)} packages, {len(groups)} licence texts, {len(nofile)} without own file")


main()
