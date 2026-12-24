"""I caratteri della shell nativa, dai file variabili di `public/fonts`.

GPUI non sceglie un peso dentro un carattere variabile: servono file fissi. Si lanciano con
`uv run --with 'fonttools[woff]' python scripts/caratteri-nativi.py` dalla radice del repository.
"""
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

FAMILIES = {
    "Literata": ("literata", [("Regular", 400), ("SemiBold", 600), ("Bold", 700)]),
    "Inter": ("inter", [("Regular", 400), ("Medium", 500), ("SemiBold", 600), ("Bold", 700)]),
    "JetBrains Mono": ("jetbrains-mono", [("Regular", 400), ("Bold", 700)]),
}
out = Path("crates/lettera-desktop/fonts")

for family, (folder, weights) in FAMILIES.items():
    file = family.replace(" ", "")
    for italic in ("", "Italic"):
        source = f"public/fonts/{folder}/{file}-Variable{'-Italic' if italic else ''}.woff2"
        for style, weight in weights:
            font = TTFont(source)
            axes = {a.axisTag: a.defaultValue for a in font["fvar"].axes} | {"wght": weight}
            font = instantiateVariableFont(font, axes)
            name = f"{style} {italic}".strip().replace("Regular Italic", "Italic")
            for table_id, value in {
                1: family, 2: name, 4: f"{family} {name}",
                6: f"{file}-{name.replace(' ', '')}", 16: family, 17: name,
            }.items():
                font["name"].setName(value, table_id, 3, 1, 0x409)
                font["name"].setName(value, table_id, 1, 0, 0)
            font["OS/2"].usWeightClass = weight
            bold = weight == 700
            selection = font["OS/2"].fsSelection & ~0b1100001
            regular = not bold and not italic
            font["OS/2"].fsSelection = selection | bool(italic) | bold << 5 | regular << 6
            font["head"].macStyle = bold | bool(italic) << 1
            font.flavor = "woff2"
            font.save(out / f"{file}-{name.replace(' ', '')}.woff2")
