"""Before and after a change of the style sheet: every screen of the catalog shot with both sheets, and the screens that differ.

One value of the sheet can reach screens one did not think of. This opens each screen of docs/ui-catalog.tsv (the same
arguments as the catalog's click) twice, with the old sheet and with the new one (`--style`), and compares the pictures.
For each screen that changed it writes before / after / the difference (the changed pixels in red over a dim copy), and a
contact sheet `changed.png` of all of them.

    python tools/style_compare.py                          # HEAD's ui.css against the working one
    python tools/style_compare.py --base-rev HEAD~3        # another commit's sheet as the old one
    python tools/style_compare.py --base old.css --new new.css
    python tools/style_compare.py --only "白紙,DC の色"     # some screens (their names in the catalog)
    python tools/style_compare.py --no-build --out DIR     # the exe built already; where the pictures go

The exe is copied to a folder of its own (a running exe cannot be replaced by the next build). The same sheet twice gives
no changed screen (the start-up says nothing of a sheet read without a mistake).
"""

import argparse
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageFilter

ROOT = pathlib.Path(__file__).resolve().parent.parent
SHEET = ROOT / "crates/app/assets/ui.css"


def catalog():
    """The screens: [(name, [args])], paths made absolute like the catalog does."""
    out = []
    for line in (ROOT / "docs/ui-catalog.tsv").read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        cols = line.split("\t")
        words = cols[3].split() if len(cols) > 3 else []
        args = [str(ROOT / w) if "/" in w and (ROOT / w).exists() else w for w in words]
        out.append((cols[1], args))
    return out


def shoot(exe, args, sheet, out, frames):
    cmd = [str(exe), *args, "--style", str(sheet), "--shot-frames", str(frames), "--screenshot", str(out)]
    try:
        subprocess.run(cmd, cwd=ROOT, timeout=90, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:
        return False
    return out.is_file()


def changed_mask(a, b, level):
    if a.size != b.size:
        b = b.resize(a.size)
    d = ImageChops.difference(a.convert("RGB"), b.convert("RGB"))
    # the largest channel: split and take the lightest of the three
    r, g, bl = d.split()
    return ImageChops.lighter(ImageChops.lighter(r, g), bl).point(lambda v: 255 if v > level else 0)


def difference(a, b, level, moving=None):
    """The number of pixels that differ by more than `level` in some channel (leaving out `moving`: the pixels that differ
    between two shots of the same sheet, such as the current's dots), and the picture of them."""
    mask = changed_mask(a, b, level)
    if moving is not None:
        mask = ImageChops.subtract(mask, moving.filter(ImageFilter.MaxFilter(5)))
    n = mask.histogram()[255]
    dim = Image.blend(b.convert("RGB"), Image.new("RGB", b.size, (0, 0, 0)), 0.6)
    red = Image.new("RGB", b.size, (255, 40, 40))
    return n, Image.composite(red, dim, mask)


def contact(rows, out, width=1500):
    """One picture of the changed screens: before | after | difference, a row each."""
    if not rows:
        return
    third = width // 3
    pics = []
    for name, imgs in rows:
        scaled = [im.resize((third, int(im.height * third / im.width))) for im in imgs]
        h = max(s.height for s in scaled)
        row = Image.new("RGB", (width, h + 4), (30, 30, 30))
        for i, s in enumerate(scaled):
            row.paste(s, (i * third, 0))
        pics.append(row)
    sheet = Image.new("RGB", (width, sum(p.height for p in pics)), (30, 30, 30))
    y = 0
    for p in pics:
        sheet.paste(p, (0, y))
        y += p.height
    sheet.save(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--base", help="the old sheet (a file)")
    ap.add_argument("--base-rev", default="HEAD", help="the old sheet from this commit (when --base is not given)")
    ap.add_argument("--new", default=str(SHEET), help="the new sheet")
    ap.add_argument("--only", help="names of screens, comma separated")
    ap.add_argument("--out", default=str(pathlib.Path(tempfile.gettempdir()) / "ccad-style-compare"))
    ap.add_argument("--frames", type=int, default=60)
    ap.add_argument("--level", type=int, default=8, help="a channel must differ by more than this")
    ap.add_argument("--no-build", action="store_true")
    a = ap.parse_args()

    out = pathlib.Path(a.out)
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    if a.base:
        base = pathlib.Path(a.base).resolve()
    else:
        text = subprocess.run(["git", "show", f"{a.base_rev}:crates/app/assets/ui.css"], cwd=ROOT, capture_output=True, encoding="utf-8")
        if text.returncode != 0:
            print(f"{a.base_rev} の ui.css を読めません: {text.stderr.strip()}")
            return 1
        base = out / "base.css"
        base.write_text(text.stdout, encoding="utf-8")
    new = pathlib.Path(a.new).resolve()
    if base.read_text(encoding="utf-8") == new.read_text(encoding="utf-8"):
        print("(前と後の表は同じです。画面が変わらないことの確かめになります)")

    if not a.no_build:
        if subprocess.run(["cargo", "build", "-q", "-p", "app"], cwd=ROOT).returncode != 0:
            print("ビルドできません")
            return 1
    exe_dir = pathlib.Path(tempfile.gettempdir()) / "circuitcad-style-compare-exe"
    exe_dir.mkdir(exist_ok=True)
    exe = exe_dir / "circuitCad.exe"
    shutil.copy2(ROOT / "target/debug/circuitCad.exe", exe)

    screens = catalog()
    if a.only:
        want = {w.strip() for w in a.only.split(",")}
        screens = [s for s in screens if s[0] in want]
    changed, failed = [], []
    for i, (name, args) in enumerate(screens):
        safe = "".join(c if c.isalnum() else "_" for c in name)
        before, after = out / f"{i:02}_{safe}_before.png", out / f"{i:02}_{safe}_after.png"
        if not (shoot(exe, args, base, before, a.frames) and shoot(exe, args, new, after, a.frames)):
            failed.append(name)
            print(f"  {name}: 撮れませんでした")
            continue
        im_a, im_b = Image.open(before), Image.open(after)
        n, diff = difference(im_a, im_b, a.level)
        if n:
            # something moves by itself? the old sheet once more, and what differs between its two shots is left out
            again = out / f"{i:02}_{safe}_again.png"
            if shoot(exe, args, base, again, a.frames):
                moving = changed_mask(im_a, Image.open(again), a.level)
                if moving.histogram()[255]:
                    n, diff = difference(im_a, im_b, a.level, moving)
                again.unlink()
        if n:
            diff.save(out / f"{i:02}_{safe}_diff.png")
            changed.append((name, [im_a, im_b, diff]))
            print(f"  {name}: {n} 画素が変わった")
        else:
            im_a.close()
            im_b.close()
            before.unlink()
            after.unlink()
            print(f"  {name}: 同じ")
    contact(changed, out / "changed.png")
    print(f"{len(screens)} 画面のうち {len(changed)} 画面が変わりました" + (f"、{len(failed)} 画面は撮れませんでした" if failed else ""))
    if changed:
        print(f"並べた図: {out / 'changed.png'} (左から 前・後・違い (赤))")
    return 0


if __name__ == "__main__":
    os.environ.setdefault("PYTHONIOENCODING", "utf-8")
    sys.exit(main())
