"""A part's pads (orange) under the maker's land of its package (blue lines), to see a mirrored, turned or mis-sized footprint.

    python tools/land.py PART [PART ...] -o OUT.png                              each part seen from above, with pin numbers and names
    python tools/land.py PART ... -o OUT.png --pdf FILE.pdf PAGE [x0,y0,x1,y1]   and that part of the data sheet's page beside
                                                                                 (PDF points from the top left)

The blue land is made from the drawing's dimensions (`crates/part-lib/lands.json`). The page is only put beside, to read the dimensions
off: a land drawing need not be to scale, and where the picture and its dimensions differ the dimensions hold. What differs is
printed too. Uses `ccad part NAME`.
"""
import json
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
PX = 60  # pixels a millimetre, beside


def part(name):
    r = subprocess.run(["cargo", "run", "-q", "-p", "cli", "--", "-c", f"part {name}"], capture_output=True, text=True, encoding="utf-8", cwd=ROOT)
    for line in r.stdout.splitlines():
        j = json.loads(line)
        if j.get("cmd") == "part":
            if not j.get("ok"):
                sys.exit(j.get("error"))
            return j
    sys.exit(r.stderr or r.stdout)


def font(size):
    for f in ("meiryo.ttc", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(f, size)
        except OSError:
            pass
    return ImageFont.load_default()


def draw_part(j):
    pads = j["pads"]
    land = (j.get("land") or {}).get("pads", [])
    names = {p["pin"]: p["name"] for p in j["pins"]}
    x0 = min(p["x"] - p["w"] / 2 for p in pads + land) - 1.2
    x1 = max(p["x"] + p["w"] / 2 for p in pads + land) + 1.2
    y0 = min(p["y"] - p["h"] / 2 for p in pads + land) - 1.2
    y1 = max(p["y"] + p["h"] / 2 for p in pads + land) + 1.6
    k = min(PX, 900 / (x1 - x0), 900 / (y1 - y0))
    im = Image.new("RGB", (int((x1 - x0) * k), int((y1 - y0) * k)), "white")
    d = ImageDraw.Draw(im)
    for p in pads:
        box = [(p["x"] - p["w"] / 2 - x0) * k, (y1 - p["y"] - p["h"] / 2) * k, (p["x"] + p["w"] / 2 - x0) * k, (y1 - p["y"] + p["h"] / 2) * k]
        if p.get("poly"):
            # a polygon pad: its corners from the pad's position
            d.polygon([((p["x"] + x - x0) * k, (y1 - p["y"] - y) * k) for x, y in p["poly"]], fill="#f3c7a0", outline="#a04000", width=2)
        else:
            d.rectangle(box, fill="#f3c7a0", outline="#a04000", width=2)
        if p.get("drill"):
            c, r = ((box[0] + box[2]) / 2, (box[1] + box[3]) / 2), p["drill"] * k / 2
            d.ellipse([c[0] - r, c[1] - r, c[0] + r, c[1] + r], fill="white", outline="black")
        n = names.get(p["pin"], "")
        d.text(((box[0] + box[2]) / 2, (box[1] + box[3]) / 2), p["pin"] + ("" if n in ("", p["pin"]) else f"\n{n}"), fill="black", font=font(max(11, int(0.28 * k))), anchor="mm", align="center")
    for p in land:
        box = [(p["x"] - p["w"] / 2 - x0) * k, (y1 - p["y"] - p["h"] / 2) * k, (p["x"] + p["w"] / 2 - x0) * k, (y1 - p["y"] + p["h"] / 2) * k]
        d.rectangle(box, outline="#1050d0", width=3)
        if p["pin"] != "*":
            d.text((box[0] + 5, box[1] + 3), p["pin"], fill="#1050d0", font=font(14))
    cx, cy = -x0 * k, y1 * k
    d.line([cx - 8, cy, cx + 8, cy], fill="blue")
    d.line([cx, cy - 8, cx, cy + 8], fill="blue")
    sizes = sorted({(p["w"], p["h"]) for p in pads})
    d.text((6, 4), f"{j['name']}  {j['footprint']}\n" + "  ".join(f"{w:g}×{h:g}" for w, h in sizes) + " mm", fill="black", font=font(15))
    return im


def main(a):
    sys.stdout.reconfigure(encoding="utf-8")
    if "-o" not in a:
        sys.exit(__doc__)
    out = a[a.index("-o") + 1]
    names = a[: a.index("-o")]
    parts = [part(n) for n in names]
    for j in parts:
        land = j.get("land")
        if land is None:
            print(f"{j['name']}: no maker's land of {j['footprint']} on file (crates/part-lib/lands.json)")
        else:
            print(f"{j['name']}: {land['package']} ({land['from']}): " + ("; ".join(land["differences"]) or "as the maker's"))
    ims = [draw_part(j) for j in parts]
    if "--pdf" in a:
        import pypdfium2
        i = a.index("--pdf")
        page = pypdfium2.PdfDocument(a[i + 1])[int(a[i + 2]) - 1]
        box = [float(v) for v in a[i + 3].split(",")] if len(a) > i + 3 and "," in a[i + 3] else [0, 0, *page.get_size()]
        s = min(8.0, 1400 / max(box[2] - box[0], box[3] - box[1]))
        im = page.render(scale=s).to_pil().crop([int(v * s) for v in box]).convert("RGB")
        ims.append(im)
    m = Image.new("RGB", (sum(i.width for i in ims) + 10 * (len(ims) - 1), max(i.height for i in ims)), "#cccccc")
    x = 0
    for i in ims:
        m.paste(i, (x, 0))
        x += i.width + 10
    m.save(out)
    print(out, m.size)


if __name__ == "__main__":
    main(sys.argv[1:])
