"""Writes the web client's WOFF2 copies of the interface fonts, losslessly, and proves it.

The web client (`web/src/app.css`) loads WOFF2: about 14 % fewer bytes on the wire than the TTFs
served with brotli, because WOFF2 stores `glyf` and `loca` in a reversible transform before
compressing. Nothing is subset or changed: every glyph, every table and every name stays as in the
TTF, so Source Code Pro keeps its Reserved Font Name (OFL FAQ: a lossless WOFF2 is not a Modified
Version). The desktop client keeps embedding the TTFs.

After writing each file, the script decodes it again and fails unless every table is byte for byte
the TTF's, except `glyf` and `loca`, which must hold the same glyphs (same outlines, components and
hinting instructions), and `head`, which may differ only by bit 11 of its flags (WOFF2 sets it after
the transform) and the checksum adjustment. WOFF2 encoders drop `DSIG` (the transform would void a
signature): it is allowed to go only when it is the empty stub, which signs nothing.

Run with fontTools 4.60 or newer and the `brotli` package, after `make-fonts.py` or a new upstream
file: `python3 design/fonts/make-web-fonts.py`.
"""
import io
import sys
from pathlib import Path

from fontTools.ttLib import TTFont, woff2

FONTS = Path(__file__).resolve().parent
WEB_FACES = [
    "MPLUSRounded1c-Regular.ttf",
    "MPLUSRounded1c-Medium.ttf",
    "MPLUSRounded1c-Bold.ttf",
    "MPLUSRounded1c-ExtraBold.ttf",
    "MPLUSRounded1c-Italic.ttf",
    "MPLUSRounded1c-BoldItalic.ttf",
    "Baloo2[wght].ttf",
    "SourceCodePro[wght].ttf",
]
# Bit 11 of head.flags: "font data is lossless after an optimising transform" (WOFF2 §5.1).
HEAD_LOSSLESS_TRANSFORM_BIT = 1 << 11
TRANSFORMED_TABLES = {"glyf", "loca"}
# DSIG version 1, no signature, no flags: the placeholder some fonts carry (Source Code Pro).
EMPTY_DIGITAL_SIGNATURE = bytes.fromhex("0000000100000000")


def glyph_description(font: TTFont, name: str) -> tuple:
    """Everything a glyph draws with: points, on-curve flags, contour ends, components, hinting."""
    glyph = font["glyf"][name]
    glyph.expand(font["glyf"])
    if glyph.isComposite():
        components = tuple(
            (component.glyphName, component.x, component.y, str(getattr(component, "transform", None)), component.flags)
            for component in glyph.components
        )
        program = glyph.program.getBytecode() if hasattr(glyph, "program") else b""
        return ("composite", components, program)
    if glyph.numberOfContours == 0:
        return ("empty",)
    coordinates, end_points, flags = glyph.getCoordinates(font["glyf"])
    on_curve = tuple(flag & 0x01 for flag in flags)
    return ("simple", tuple(coordinates), tuple(end_points), on_curve, glyph.program.getBytecode())


def assert_lossless(ttf_path: Path, woff2_bytes: bytes) -> None:
    original = TTFont(ttf_path)
    decoded_stream = io.BytesIO()
    woff2.decompress(io.BytesIO(woff2_bytes), decoded_stream)
    decoded_stream.seek(0)
    decoded = TTFont(decoded_stream)
    original_tags = set(original.reader.keys())
    if "DSIG" in original.reader and original.reader["DSIG"] == EMPTY_DIGITAL_SIGNATURE:
        original_tags.discard("DSIG")
    if original_tags != set(decoded.reader.keys()):
        raise SystemExit(f"{ttf_path.name}: the WOFF2 has other tables")
    for tag in original_tags:
        if tag in TRANSFORMED_TABLES or tag == "head":
            continue
        if original.reader[tag] != decoded.reader[tag]:
            raise SystemExit(f"{ttf_path.name}: table {tag} changed")
    original_head, decoded_head = original.reader["head"], decoded.reader["head"]
    # checkSumAdjustment is bytes 8-11, flags bytes 16-17.
    if original_head[:8] + original_head[12:16] + original_head[18:] != decoded_head[:8] + decoded_head[12:16] + decoded_head[18:]:
        raise SystemExit(f"{ttf_path.name}: table head changed beyond its flags")
    if (original["head"].flags | HEAD_LOSSLESS_TRANSFORM_BIT) != (decoded["head"].flags | HEAD_LOSSLESS_TRANSFORM_BIT):
        raise SystemExit(f"{ttf_path.name}: head flags changed beyond bit 11")
    if original.getGlyphOrder() != decoded.getGlyphOrder():
        raise SystemExit(f"{ttf_path.name}: glyph order changed")
    for name in original.getGlyphOrder():
        if glyph_description(original, name) != glyph_description(decoded, name):
            raise SystemExit(f"{ttf_path.name}: glyph {name} changed")


def main() -> None:
    for face in WEB_FACES:
        ttf_path = FONTS / face
        woff2_path = ttf_path.with_suffix(".woff2")
        compressed = io.BytesIO()
        woff2.compress(io.BytesIO(ttf_path.read_bytes()), compressed)
        assert_lossless(ttf_path, compressed.getvalue())
        woff2_path.write_bytes(compressed.getvalue())
        print(f"{woff2_path.name}: {len(compressed.getvalue())} bytes, lossless", file=sys.stderr)


if __name__ == "__main__":
    main()
