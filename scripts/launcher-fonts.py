#!/usr/bin/env python3
"""Writes the fonts of crates/launcher/assets/fonts that only have the letters that the launcher writes.

Run it when a Japanese or a Chinese text of the launcher changes: a test says which letters are missing. It needs the
packages fonttools and brotli of Python, the fonts Noto Serif CJK and Noto Sans CJK of Fedora, and a folder with these
packages of npm, unpacked under their names:

    @fontsource/shippori-mincho-b1    @fontsource/eb-garamond    @fontsource/ibm-plex-mono
"""

import io
import sys
import tomllib
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from fontTools import merge, subset
from fontTools.ttLib import TTCollection, TTFont
from fontTools.varLib import instancer

ROOT = Path(__file__).parent.parent
TEXTS = ROOT / "crates/engine/src/launcher"
OUTPUT = ROOT / "crates/launcher/assets/fonts"
NOTO = Path("/usr/share/fonts")
SERIF = NOTO / "google-noto-serif-cjk-vf-fonts/NotoSerifCJK-VF.ttc"
SANS = NOTO / "google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc"
LANGUAGES = {"japanese": "JP", "simplified-chinese": "SC", "traditional-chinese": "TC"}
ALPHABETS = ["latin", "latin-ext", "vietnamese", "cyrillic", "cyrillic-ext", "greek", "greek-ext"]
FIRST_ASIAN = 0x2E80


def letters(language):
    """The letters of the texts of a version, without those that the other fonts have."""
    texts = tomllib.loads((TEXTS / f"{language}.toml").read_text(encoding="utf-8"))
    return sorted({ord(letter) for text in texts.values() for letter in text if ord(letter) >= FIRST_ASIAN})


def again(font):
    """The same font, read from its file."""
    file = io.BytesIO()
    font.save(file)
    file.seek(0)
    return TTFont(file)


def write(font, wanted, name):
    options = subset.Options(layout_features=[], hinting=False, name_IDs=[0, 2, 13, 14], notdef_outline=True)
    options.drop_tables += ["vhea", "vmtx", "VORG", "BASE", "GPOS", "GSUB", "GDEF", "STAT"]
    smaller = subset.Subsetter(options)
    smaller.populate(unicodes=wanted)
    smaller.subset(font)
    font.flavor = None
    # The licenses keep some names, like Plex, for the fonts that nobody changed.
    for number in (1, 4, 6):
        font["name"].setName(f"SGP-{Path(name).stem}", number, 3, 1, 0x409)
    font.save(OUTPUT / name)
    missing = "".join(chr(letter) for letter in wanted if letter not in font.getBestCmap())
    return f"{name}: {(OUTPUT / name).stat().st_size} bytes, " + (f"without {missing}" if missing else "every letter")


def noto(collection, language, weight, name):
    wanted = letters(language)
    family = f"CJK {LANGUAGES[language]}"
    number = next(
        number
        for number, font in enumerate(TTCollection(collection, lazy=True).fonts)
        if family in font["name"].getDebugName(1) and "Mono" not in font["name"].getDebugName(1)
    )
    # The weight is chosen on the few letters that stay: it takes minutes on all of them.
    font = TTFont(collection, fontNumber=number)
    smaller = subset.Subsetter(subset.Options(layout_features=[]))
    smaller.populate(unicodes=wanted)
    smaller.subset(font)
    return write(again(instancer.instantiateVariableFont(again(font), {"wght": weight})), wanted, name)


def shippori(folder, name):
    files = folder / "shippori-mincho-b1/package/files"
    return write(TTFont(files / "shippori-mincho-b1-japanese-800-normal.woff2"), letters("japanese"), name)


def european(folder, family, weight, name):
    """The letters of every alphabet of Europe, and of Vietnamese, which are in as many files."""
    parts = []
    for alphabet in ALPHABETS:
        path = folder / f"{family}/package/files/{family}-{alphabet}-{weight}-normal.woff2"
        if path.exists():
            font = TTFont(path)
            for table in {"GPOS", "GSUB", "GDEF", "STAT"} & set(font.keys()):
                del font[table]
            font.flavor = None
            file = io.BytesIO()
            font.save(file)
            file.seek(0)
            parts.append(file)
    font = merge.Merger(merge.Options(drop_tables=["GPOS", "GSUB", "GDEF"])).merge(parts)
    return write(font, sorted(font.getBestCmap()), name)


def main():
    folder = Path(sys.argv[1])
    works = [(noto, SANS, language, 700, f"{language}-text.otf") for language in LANGUAGES]
    works += [(noto, SERIF, language, 800, f"{language}-title.otf") for language in LANGUAGES if language != "japanese"]
    works += [
        (shippori, folder, "japanese-title.otf"),
        (european, folder, "eb-garamond", 500, "other-title.ttf"),
        (european, folder, "ibm-plex-mono", 700, "other-text.ttf"),
    ]
    with ProcessPoolExecutor(6) as pool:
        for work in [pool.submit(*work) for work in works]:
            print(work.result())


if __name__ == "__main__":
    main()
