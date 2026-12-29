#!/usr/bin/env python3
"""Writes crates/app/assets/licenses.txt: the libraries and the code of others that the program is made of, and their
licenses.

Run it when a test says that the file is out of date. It needs cargo, which gives the files of the libraries.
"""

import json
import re
import subprocess
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).parent.parent
OUTPUT = ROOT / "crates/app/assets/licenses.txt"
WINDOWS = "x86_64-pc-windows-msvc"
# The Windows launcher is in the program of each system.
PROGRAMS = [
    ("steins-gate-patcher", WINDOWS),
    ("steins-gate-patcher", "x86_64-unknown-linux-gnu"),
    ("sgp-launcher", WINDOWS),
]
# The first words of each license, and its last ones if something else can follow in the same file. When a library
# gives a choice, the first license of this list is taken.
LICENSES = {
    "MIT": ("MIT License", "Permission is hereby granted, free of charge", "dealings in the software"),
    "MIT-0": ("MIT No Attribution License", "Permission is hereby granted, free of charge", None),
    "Zlib": ("zlib License", "This software is provided 'as-is'", None),
    "ISC": ("ISC License", "Permission to use, copy, modify, and/or distribute", "performance of this software."),
    "BSD-2-Clause": ("BSD 2-Clause License", "Redistribution and use in source and binary forms", None),
    "BSD-3-Clause": ("BSD 3-Clause License", "Redistribution and use in source and binary forms", None),
    "BSL-1.0": ("Boost Software License 1.0", "Permission is hereby granted, free of charge", None),
    "Unicode-3.0": ("Unicode License V3", "NOTICE TO USER:", None),
    "Apache-2.0": ("Apache License 2.0", "Apache License Version 2.0, January 2004", "end of terms and conditions"),
    "CDLA-Permissive-2.0": (
        "Community Data License Agreement, Permissive, Version 2.0",
        "This is the Community Data License Agreement",
        None,
    ),
    "GPL-3.0-only": (
        "GNU General Public License, version 3",
        "GNU GENERAL PUBLIC LICENSE Version 3, 29 June 2007",
        "end of terms and conditions",
    ),
}
# What tells apart those that start with the same words.
MARKS = {
    "MIT": "permission notice",
    "BSD-3-Clause": "neither the name",
    "BSL-1.0": "machine-executable object code",
}
RIVALS = {"MIT": ["BSL-1.0"], "MIT-0": ["MIT", "BSL-1.0"], "BSD-2-Clause": ["BSD-3-Clause"]}
# A library that says whose work it is at the top of each file of its code, next to these words of the license.
IN_THE_CODE = {"ring": {"Apache-2.0": "Licensed under the Apache License", "ISC": "Permission to use, copy, modify"}}
# Code of others that is in this repository, where cargo does not see it: the folder has a file for the license, and each
# file of code says whose it is.
COPIED = [("binkr-core 0.5.0, binkr-audio 0.5.0", "GPL-3.0-only", "crates/engine/src/bink")]
# It is in every program written in Rust, and in no list of libraries.
STANDARD_LIBRARY = ("the standard library of Rust", ("Copyright (c) The Rust Project Contributors",))


def cargo(*arguments):
    command = ["cargo", *arguments, "--locked"]
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def libraries():
    """The libraries that are in the program and in its launcher, on one system or the other."""
    packages = json.loads(cargo("metadata", "--format-version=1"))["packages"]
    known = {(package["name"], package["version"]): package for package in packages}
    found = set()
    for program, system in PROGRAMS:
        tree = ["tree", "-p", program, "-e", "normal,no-proc-macro", "--target", system]
        for line in cargo(*tree, "--prefix", "none", "--format", "{p}").splitlines():
            name, version = line.split()[:2]
            found.add((name, version.removeprefix("v")))
    return [known[key] for key in sorted(found) if known[key]["source"]]


def chosen(expression):
    """The licenses to follow: one for each choice that a library gives."""
    for part in expression.replace("/", " OR ").split(" AND "):
        choices = part.strip(" ()").split(" OR ")
        yield next(license for license in LICENSES if license in choices)


def files(package):
    """The names and the texts of the files that speak of licenses."""
    folder = Path(package["manifest_path"]).parent
    for path in sorted(folder.iterdir()):
        if re.match(r"licen[sc]e|copying|copyright|notice|unlicense", path.name, re.IGNORECASE):
            for file in sorted(path.iterdir()) if path.is_dir() else [path]:
                text = file.read_text(encoding="utf-8", errors="replace")
                yield file.name.upper(), re.sub(r"^// ?", "", text, flags=re.MULTILINE)


def authors_of_the_code(package, license):
    """One notice for each author, from their first year to their last, when a library has them in its code."""
    words = IN_THE_CODE.get(package["name"], {}).get(license)
    years = defaultdict(set)
    for path in sorted(Path(package["manifest_path"]).parent.rglob("*")) if words else []:
        if path.suffix not in {".c", ".h", ".inl", ".pl", ".rs", ".S"}:
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        if words in text:
            for start, author in re.findall(r"copyright(?: \(c\))? (\d[\d, -]+) (.+)", text, re.IGNORECASE):
                years[re.sub(r"[ */]+$", "", author)].update(re.findall(r"\d{4}", start))
    spans = {author: "-".join(sorted({min(found), max(found)})) for author, found in years.items()}
    return "\n".join(f"Copyright {spans[author]} {author}" for author in sorted(spans))


def authors_of_the_copy(folder, license):
    """The notices at the top of the files of a folder that have this license."""
    texts = [path.read_text(encoding="utf-8") for path in sorted((ROOT / folder).glob("*.rs"))]
    texts = [text for text in texts if text.startswith(f"// SPDX-License-Identifier: {license}\n")]
    return tuple(dict.fromkeys(line for text in texts for line in re.findall(r"^// (Copyright .+)", text, re.MULTILINE)))


def plain(text):
    """The words alone: they are not on the same lines everywhere."""
    for quote in ["“", "”", "``", "''"]:
        text = text.replace(quote, '"')
    return " ".join(text.replace("*", "").lower().split()).rstrip(".")


def look_for(words, text):
    return re.search(r"\s+".join(map(re.escape, words.split())), text, re.IGNORECASE)


def body(license, text):
    """The text of a license, without what is above it. Nothing if this is another one."""
    _, first, last = LICENSES[license]
    start = look_for(first, text)
    marks = [MARKS[rival] for rival in RIVALS.get(license, [])]
    if not start or MARKS.get(license, "") not in plain(text) or any(mark in plain(text) for mark in marks):
        return None
    text = text[start.start() :].rstrip()
    end = last and look_for(last, text)
    return text[: end.end()] + "." * (license == "MIT") if end else text


def notices(package, texts):
    """The lines that say whose work it is."""
    found = []
    for line in "\n".join(texts).splitlines():
        line = line.strip(" \t*#/|-")
        is_notice = re.match(r"copyright\b.*(\d|\(c\)|©|the )|© ?\d|\(c\) \d", line, re.IGNORECASE)
        if is_notice and not re.search(r"[\[{<](yyyy|year)", line) and line not in found:
            found.append(line)
    if any(re.search(r"[a-z]{3}", line[9:], re.IGNORECASE) for line in found):
        return tuple(found)
    # Some only give a year, or nothing.
    authors = ", ".join(author.split("<")[0].strip() for author in package["authors"])
    return (*found, f"By {authors}" if authors else f"From {package['repository']}")


def shown(text):
    """The paragraphs of a text, each on one line: the window cuts them where it ends."""
    text = re.sub(r"^#+ ", "", text, flags=re.MULTILINE)
    items = re.sub(r"\n(?=\s*(?:\*|-|\d+\.|\([a-z]\)) )", "\n\n", text)
    return "\n\n".join(" ".join(paragraph.split()) for paragraph in re.split(r"\n\s*\n", items))


def main():
    # The works that come with each text, together when they are from the same people.
    works, texts, alone = defaultdict(lambda: defaultdict(list)), {}, []
    for package in libraries():
        name, read = f"{package['name']} {package['version']}", list(files(package))
        about = [text for title, text in read if re.search("COPYRIGHT|NOTICE|THIRD", title)]
        for license in chosen(package["license"]):
            found = [(text, body(license, text)) for _, text in read if body(license, text)]
            if found:
                text, words = found[0]
                key = (license, plain(words))
                texts.setdefault(key, words)
                above = authors_of_the_code(package, license) or text.split(words[:40])[0]
                works[key][notices(package, [above, *about])].append(name)
            else:
                alone.append((license, name, notices(package, about)))
    for name, license, folder in COPIED:
        words = body(license, (ROOT / folder / "LICENSE").read_text(encoding="utf-8"))
        key = (license, plain(words))
        texts.setdefault(key, words)
        works[key][authors_of_the_copy(folder, license)].append(name)
    name, notice = STANDARD_LIBRARY
    alone.append(("MIT", name, notice))
    for license, name, notice in alone:
        usual = max((key for key in texts if key[0] == license), key=lambda key: len(works[key]))
        works[usual][notice].append(name)

    order = list(LICENSES)
    out = []
    for key in sorted(texts, key=lambda key: (order.index(key[0]), -len(works[key]))):
        out.append(f"# {LICENSES[key[0]][0]}\n")
        for notice, names in sorted(works[key].items(), key=lambda work: min(work[1]).lower()):
            out += [", ".join(sorted(names)), *(f"    {line}" for line in notice)]
        out.append(f"\n{shown(texts[key])}\n")
    OUTPUT.write_text("\n".join(out), encoding="utf-8", newline="\n")
    count = sum(len(names) for work in works.values() for names in work.values())
    print(f"{OUTPUT.relative_to(ROOT)}: {count} works, {len(texts)} texts.")


if __name__ == "__main__":
    main()
