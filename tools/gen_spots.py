"""Cuts the pictures of the web page (docs/images/spot, docs/images/en/spot) out of the README's screenshots, so that both show the
same version of the screen. Run by tools/gen_screenshots.ps1; the pages are docs/index.html and docs/en/index.html.
"""
import os

from PIL import Image

IMAGES = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "docs", "images")

# name: the box on the 1920-wide screenshot (left, top, right, bottom)
CROPS = {
    "schematic-dc": (400, 70, 1920, 950),
    "prototype": (0, 60, 1690, 640),
    "order": (400, 40, 1400, 830),
    "bench": (0, 45, 1780, 955),
}


def main():
    for lang in ("", "en"):
        for name, box in CROPS.items():
            pic = Image.open(os.path.join(IMAGES, lang, name + ".png")).convert("RGB")
            pic.crop(box).save(os.path.join(IMAGES, lang, "spot", name + ".png"), optimize=True)


if __name__ == "__main__":
    main()
