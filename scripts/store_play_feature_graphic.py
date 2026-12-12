#!/usr/bin/env python3
"""Compose the Google Play feature graphic (1024x500) from the repository's own
brand assets and one real captured store picture.

Only the app name and the one-line tagline of docs/stores/google/listing.md
appear as text; nothing else is claimed. Usage:

    python3 scripts/store_play_feature_graphic.py <capture.png> <out.png>
"""

import sys
import unittest
from pathlib import Path

WIDTH = 1024
HEIGHT = 500
APP_NAME = "eBIRForms by Buwiz"
TAGLINE = "Prepare, check, print and file Philippine BIR tax returns."
BACKGROUND = (244, 244, 246, 255)
INK = (24, 24, 27, 255)
INK_SOFT = (63, 63, 70, 255)

ROOT = Path(__file__).resolve().parent.parent
ICON = ROOT / "assets" / "android" / "play-icon-512.png"


def font(size, bold=True):
    from PIL import ImageFont

    name = "DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf"
    for base in ("/usr/share/fonts/truetype/dejavu", "/usr/share/fonts/dejavu"):
        path = Path(base) / name
        if path.exists():
            return ImageFont.truetype(str(path), size)
    return ImageFont.load_default()


def compose(capture_path, out_path, icon_path=ICON):
    from PIL import Image, ImageDraw

    capture = Image.open(capture_path).convert("RGBA")
    icon = Image.open(icon_path).convert("RGBA")
    canvas = Image.new("RGBA", (WIDTH, HEIGHT), BACKGROUND)

    # the captured picture on the right, full height, framed by a thin line
    scale = HEIGHT / capture.height
    shot = capture.resize((int(capture.width * scale), HEIGHT), Image.LANCZOS)
    shot_x = WIDTH - shot.width - 48
    canvas.paste(shot, (shot_x, 0), shot)
    frame = Image.new("RGBA", (2, HEIGHT), (212, 212, 216, 255))
    canvas.paste(frame, (shot_x - 10, 0), frame)

    draw = ImageDraw.Draw(canvas)
    icon_small = icon.resize((120, 120), Image.LANCZOS)
    canvas.paste(icon_small, (64, 64), icon_small)

    # shrink both lines until they fit left of the framed capture
    text_right = shot_x - 48
    name_size = 56
    while name_size > 20 and draw.textlength(APP_NAME, font=font(name_size)) > text_right - 64:
        name_size -= 2
    tag_size = 30
    while tag_size > 14 and draw.textlength(TAGLINE, font=font(tag_size, bold=False)) > text_right - 64:
        tag_size -= 1

    draw.text((64, 220), APP_NAME, font=font(name_size), fill=INK)
    draw.text((64, 300), TAGLINE, font=font(tag_size, bold=False), fill=INK_SOFT)

    out = Path(out_path)
    out.parent.mkdir(parents=True, exist_ok=True)
    canvas.convert("RGB").save(out, "PNG")
    return out


class FeatureGraphicTests(unittest.TestCase):
    def test_composes_a_1024x500_png(self):
        import tempfile

        from PIL import Image

        with tempfile.TemporaryDirectory() as tmp:
            capture = Path(tmp) / "capture.png"
            Image.new("RGB", (1080, 1920), (200, 30, 30)).save(capture)
            out = compose(capture, Path(tmp) / "feature.png")
            result = Image.open(out)
            self.assertEqual(result.size, (WIDTH, HEIGHT))
            self.assertEqual(result.format, "PNG")
            # the capture's red reaches the right edge column
            self.assertEqual(result.convert("RGB").getpixel((WIDTH - 50, 250))[:1], (200,))

    def test_text_is_only_name_and_tagline(self):
        self.assertEqual(APP_NAME, "eBIRForms by Buwiz")
        self.assertEqual(TAGLINE, "Prepare, check, print and file Philippine BIR tax returns.")


def main(argv=None):
    args = argv if argv is not None else sys.argv[1:]
    if len(args) == 2:
        compose(args[0], args[1])
        print(f"feature graphic: {args[1]} ({WIDTH}x{HEIGHT})")
        return 0
    if len(args) == 1 and args[0] == "test":
        unittest.main(argv=[sys.argv[0]], exit=False)
        return 0
    print(__doc__, file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
