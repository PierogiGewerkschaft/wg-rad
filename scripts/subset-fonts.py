#!/usr/bin/env python3
"""Shrink the fonts in assets/font. Needs `pip install fonttools`.

Run this after using a new emoji in src/ui.rs (the test in src/fonts.rs fails until you do).

- FiraSans-Bold.ttf, NotoEmoji-Regular.ttf: keep every character, drop the hinting and
  OpenType layout tables, which egui does not read.
- NotoEmoji-UI.ttf: only the symbols the interface itself uses. It is built into the wasm;
  the full emoji font is downloaded when a player name needs it.
"""
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
FONTS = ROOT / "assets/font"


def write_subset(source, target, characters=None):
    font = TTFont(FONTS / source)
    options = subset.Options()
    options.hinting = False
    options.layout_features = []
    options.name_IDs = [0, 1, 2, 13, 14]
    options.notdef_outline = True
    options.drop_tables += ["GSUB", "GPOS", "GDEF", "DSIG", "STAT"]
    available = set(font.getBestCmap())
    wanted = available if characters is None else available & characters
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=wanted)
    subsetter.subset(font)
    font.save(FONTS / target)
    return available


fira = write_subset("FiraSans-Bold.ttf", "FiraSans-Bold.ttf")
write_subset("NotoEmoji-Regular.ttf", "NotoEmoji-Regular.ttf")
used = {ord(c) for c in (ROOT / "src/ui.rs").read_text(encoding="utf-8")}
write_subset("NotoEmoji-Regular.ttf", "NotoEmoji-UI.ttf", used - fira)
for path in sorted(FONTS.glob("*.ttf")):
    print(path.name, path.stat().st_size)
