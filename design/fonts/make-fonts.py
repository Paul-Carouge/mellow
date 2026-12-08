"""Writes the interface fonts both clients embed, from the upstream files of google/fonts.

M PLUS Rounded 1c (body, every text that is not a title) and Baloo 2 (titles, buttons) are cut down
to what Figtree, their predecessor, covered: Latin with its accents (Western, Central European,
Romanian), punctuation, currency, a few arrows and maths signs. The upstream M PLUS files carry
Japanese and weigh 3.3 MB each, Baloo 2 carries Devanagari; adding Greek, Cyrillic and Vietnamese
would more than double each face, so those scripts fall back to the system's fonts, as with Figtree.
Combining marks (U+0300–036F) are left out too: M PLUS pulls 400 glyphs in with them, and text comes
precomposed. Emoji-capable symbols (U+2600–27BF, geometric shapes, ℹ) are left out so the colour
emoji font draws them.

- `design/fonts/MPLUSRounded1c-*.ttf`: static weights 400, 500, 700, 800, and obliques at 400 and
  700 (M PLUS has no italic; both clients use these slanted copies so italics look the same).
- `design/fonts/Baloo2[wght].ttf`: the variable font (wght 400–800), for the web client.
- `design/fonts/desktop/`: what the desktop client adds. GPUI's Linux text system registers a
  variable font as one face at its default weight, so Baloo 2 gets static faces; M PLUS has no 600,
  so its Bold is copied as a 600 face and every platform's font matching lands on the same face.

Run with fontTools 4.60 or newer, the upstream folder as argument (files listed in README.md):
`python3 design/fonts/make-fonts.py <folder with the google/fonts files>`.
"""
import math
import sys
from pathlib import Path

from fontTools import subset
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

FONTS = Path(__file__).resolve().parent
DESKTOP = FONTS / "desktop"
BODY_FAMILY = "M PLUS Rounded 1c"
HEADING_FAMILY = "Baloo 2"
BODY_WEIGHTS = {400: "Regular", 500: "Medium", 700: "Bold", 800: "ExtraBold"}
HEADING_DESKTOP_WEIGHTS = {700: "Bold", 800: "ExtraBold"}
# tan(11°), close to the slant browsers give a font without italic.
OBLIQUE_SKEW = math.tan(math.radians(11))
NARROW_NO_BREAK_SPACE = 0x202F
THIN_SPACE = 0x2009
UNICODE_RANGES = [
    (0x0020, 0x007E), (0x00A0, 0x017F), (0x0192, 0x0192), (0x0218, 0x021B), (0x02BB, 0x02BC),
    (0x02C6, 0x02DD), (0x2000, 0x206F), (0x20A0, 0x20CF), (0x2116, 0x2116), (0x2122, 0x2122),
    (0x2190, 0x2199), (0x2212, 0x2212), (0x2215, 0x2215), (0x221E, 0x221E), (0x2248, 0x2248),
    (0x2260, 0x2260), (0x2264, 0x2265), (0xFB01, 0xFB02), (0xFFFD, 0xFFFD),
]
UNICODES = [
    code
    for first, last in UNICODE_RANGES
    for code in range(first, last + 1)
]
REGULAR_BIT, BOLD_BIT, ITALIC_BIT = 1 << 6, 1 << 5, 1 << 0
MAC_BOLD_BIT, MAC_ITALIC_BIT = 1 << 0, 1 << 1


def map_narrow_no_break_space(font: TTFont) -> None:
    """French puts U+202F before « ? ! : »; neither font has it, so it takes the thin space's glyph."""
    for table in font["cmap"].tables:
        if table.isUnicode() and THIN_SPACE in table.cmap:
            table.cmap.setdefault(NARROW_NO_BREAK_SPACE, table.cmap[THIN_SPACE])


def subset_font(font: TTFont) -> None:
    map_narrow_no_break_space(font)
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.name_languages = ["*"]
    options.notdef_outline = True
    options.glyph_names = False
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=UNICODES)
    subsetter.subset(font)


def name_face(font: TTFont, family: str, style: str, weight: int, is_italic: bool) -> None:
    """Names a face the way the OpenType model expects: RIBBI styles under the family, other
    weights as their own legacy family, all under one typographic family."""
    is_bold = weight == 700
    ribbi_style = {(False, False): "Regular", (True, False): "Bold", (False, True): "Italic", (True, True): "Bold Italic"}
    is_ribbi = weight in (400, 700)
    legacy_family = family if is_ribbi else f"{family} {style.removesuffix(' Italic')}"
    legacy_style = ribbi_style[(is_bold, is_italic)] if is_ribbi else ("Italic" if is_italic else "Regular")
    full_name = family if style == "Regular" else f"{family} {style}"
    postscript_name = f"{family.replace(' ', '')}-{style.replace(' ', '')}"
    names = font["name"]
    for name_id in (1, 2, 3, 4, 6, 16, 17, 21, 22, 25):
        names.removeNames(nameID=name_id)
    for name_id, text in (
        (1, legacy_family), (2, legacy_style), (3, f"{postscript_name};mellow"),
        (4, full_name), (6, postscript_name), (16, family), (17, style),
    ):
        names.setName(text, name_id, 3, 1, 0x409)
    os2 = font["OS/2"]
    os2.usWeightClass = weight
    os2.fsSelection &= ~(REGULAR_BIT | BOLD_BIT | ITALIC_BIT)
    os2.fsSelection |= (BOLD_BIT if is_bold and is_ribbi else 0) | (ITALIC_BIT if is_italic else 0)
    if not is_italic and not (is_bold and is_ribbi):
        os2.fsSelection |= REGULAR_BIT
    head = font["head"]
    head.macStyle = (MAC_BOLD_BIT if is_bold else 0) | (MAC_ITALIC_BIT if is_italic else 0)


def slant(font: TTFont) -> None:
    """Skews every outline. Composite glyphs are decomposed first, or their parts would slant twice;
    hinting goes, being written for upright outlines.
    shortcut: mark anchors (GPOS) stay upright, so a combining accent sits a little left of its
    slanted base; precomposed letters (é, ç…) are unaffected. Fine until a script needs marks."""
    glyph_set = font.getGlyphSet()
    glyf = font["glyf"]
    hmtx = font["hmtx"]
    recordings = {}
    for name in font.getGlyphOrder():
        recording = DecomposingRecordingPen(glyph_set)
        glyph_set[name].draw(recording)
        recordings[name] = recording
    for name, recording in recordings.items():
        pen = TTGlyphPen(None)
        recording.replay(TransformPen(pen, (1, 0, OBLIQUE_SKEW, 1, 0, 0)))
        glyph = pen.glyph()
        glyph.recalcBounds(glyf)
        glyf[name] = glyph
        advance, _ = hmtx[name]
        hmtx[name] = (advance, getattr(glyph, "xMin", 0))
    for table in ("fpgm", "prep", "cvt ", "hdmx", "LTSH", "VDMX"):
        if table in font:
            del font[table]
    font["post"].italicAngle = -math.degrees(math.atan(OBLIQUE_SKEW))
    font["hhea"].caretSlopeRise = 1000
    font["hhea"].caretSlopeRun = round(OBLIQUE_SKEW * 1000)


def body_font(upstream: Path, style: str) -> TTFont:
    font = TTFont(upstream / f"MPLUSRounded1c-{style}.ttf")
    subset_font(font)
    # Japanese vertical metrics, of no use once the CJK glyphs are gone.
    for table in ("vhea", "vmtx"):
        if table in font:
            del font[table]
    return font


def write_body_fonts(upstream: Path) -> None:
    for weight, style in BODY_WEIGHTS.items():
        font = body_font(upstream, style)
        name_face(font, BODY_FAMILY, style, weight, is_italic=False)
        font.save(FONTS / f"MPLUSRounded1c-{style}.ttf")
    semibold = body_font(upstream, "Bold")
    name_face(semibold, BODY_FAMILY, "SemiBold", 600, is_italic=False)
    semibold.save(DESKTOP / "MPLUSRounded1c-SemiBold.ttf")
    for weight, upright_style, italic_style in ((400, "Regular", "Italic"), (700, "Bold", "Bold Italic")):
        font = body_font(upstream, upright_style)
        slant(font)
        name_face(font, BODY_FAMILY, italic_style, weight, is_italic=True)
        font.save(FONTS / f"MPLUSRounded1c-{italic_style.replace(' ', '')}.ttf")


def write_heading_fonts(upstream: Path) -> None:
    variable = TTFont(upstream / "Baloo2[wght].ttf")
    subset_font(variable)
    variable.save(FONTS / "Baloo2[wght].ttf")
    for weight, style in HEADING_DESKTOP_WEIGHTS.items():
        font = instantiateVariableFont(
            TTFont(FONTS / "Baloo2[wght].ttf"), {"wght": weight}, updateFontNames=True, static=True
        )
        font.save(DESKTOP / f"Baloo2-{style}.ttf")


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("usage: make-fonts.py <folder with the google/fonts files>")
    upstream = Path(sys.argv[1])
    DESKTOP.mkdir(exist_ok=True)
    write_body_fonts(upstream)
    write_heading_fonts(upstream)


if __name__ == "__main__":
    main()
