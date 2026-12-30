"""Data sheets into microohm-meter/ (not in git: they are the makers'), looked at before they are fetched.

    python tools/getds.py look URL [URL ...]     is there a PDF, and how large: four bytes are asked for and nothing is saved
    python tools/getds.py get URL [URL ...]      save these PDFs, looked at before (--all: every one looked at and not fetched yet, those of
                                                 earlier days as well)
    python tools/getds.py list                   what is there and where it came from

`look` first, show the names, the sites and the sizes, and `get` only what was agreed to: `get` refuses an address that was not
looked at. Where each file came from goes into microohm-meter/sources.tsv (name, size, sha256, day, address). One request at a time,
as anyone's browser would say who it is; a site that answers 403 or asks for a person is left alone.
"""
import datetime
import hashlib
import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

DIR = Path(__file__).resolve().parent.parent / "microohm-meter"
LOOKED = DIR / "looked.json"
SOURCES = DIR / "sources.tsv"
# sites that refuse automatic downloads: their files are saved by a person in a browser
REFUSE = {"tdk.com": "TDK", "yuden.co.jp": "太陽誘電", "ty-top.com": "太陽誘電"}
AGENT = "Mozilla/5.0 (data sheet reader)"


def refused(url):
    host = urllib.parse.urlparse(url).hostname or ""
    return next((who for h, who in REFUSE.items() if host == h or host.endswith("." + h)), None)


def ask(url, headers=None, timeout=60):
    return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": AGENT, **(headers or {})}), timeout=timeout)


def name_of(url, head):
    said = head.get("Content-Disposition") or ""
    if "filename=" in said:
        name = said.split("filename=", 1)[1].split(";")[0].strip(' "')
    else:
        name = urllib.parse.unquote(urllib.parse.urlparse(url).path.rsplit("/", 1)[-1])
    # (a name, never a path)
    name = "".join(c for c in name.replace("\\", "/").rsplit("/", 1)[-1] if c not in '<>:"|?*' and ord(c) > 31).strip(". ") or "sheet"
    return name if name.lower().endswith(".pdf") else name + ".pdf"


def look(urls):
    seen = json.loads(LOOKED.read_text(encoding="utf-8")) if LOOKED.exists() else {}
    ok = True
    for i, url in enumerate(urls):
        if i:
            time.sleep(1)
        who = refused(url)
        if not url.startswith("https://") or who:
            print(f"NO   {url}\n     " + (f"{who} refuses automatic downloads: save it in a browser" if who else "an https address, please"))
            ok = False
            continue
        try:
            with ask(url, {"Range": "bytes=0-3"}) as r:
                first, head = r.read(4), r.headers
                size = (head.get("Content-Range") or "").rpartition("/")[2] or (head.get("Content-Length") if r.status == 200 else None)
        except (urllib.error.URLError, TimeoutError, OSError) as e:
            print(f"NO   {url}\n     {e}")
            ok = False
            continue
        if first != b"%PDF":
            print(f"NO   {url}\n     not a PDF ({head.get('Content-Type')}): a page that asks for something, or the wrong address")
            ok = False
            continue
        name = name_of(url, head)
        size = int(size) if size and size.isdigit() else None
        seen[url] = {"name": name, "size": size}
        there = " (there already)" if (DIR / name).exists() else ""
        print(f"PDF  {name}  {f'{size / 1e6:.2f} MB' if size else 'size not told'}  {urllib.parse.urlparse(url).hostname}{there}\n     {url}")
    LOOKED.write_text(json.dumps(seen, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    return ok


def get(urls):
    seen = json.loads(LOOKED.read_text(encoding="utf-8")) if LOOKED.exists() else {}
    if urls == ["--all"]:
        urls = list(seen)
    if not urls:
        # what was looked at on another day and not agreed to is still in the list: nothing is fetched without its name
        sys.exit("name the addresses to fetch (or --all). Looked at and not fetched yet:\n" + "\n".join(seen))
    ok = True
    for i, url in enumerate(urls):
        if url not in seen:
            print(f"NO   {url}\n     look at it first (getds.py look), so that its size and site can be agreed to")
            ok = False
            continue
        if i:
            time.sleep(1)
        want = seen[url]
        try:
            with ask(url, timeout=120) as r:
                data = r.read(200_000_001)
        except (urllib.error.URLError, TimeoutError, OSError) as e:
            print(f"NO   {url}\n     {e}")
            ok = False
            continue
        if data[:4] != b"%PDF" or (want["size"] and len(data) != want["size"]):
            print(f"NO   {url}\n     not the file that was looked at ({len(data)} bytes)")
            ok = False
            continue
        f = DIR / want["name"]
        sha = hashlib.sha256(data).hexdigest()
        if f.exists() and hashlib.sha256(f.read_bytes()).hexdigest() != sha:
            # another edition: the one the bundled parts were read from stays under its name
            f = f.with_stem(f"{f.stem}_{datetime.date.today():%Y%m%d}")
        f.write_bytes(data)
        with SOURCES.open("a", encoding="utf-8", newline="\n") as s:
            s.write(f"{f.name}\t{len(data)}\t{sha}\t{datetime.date.today()}\t{url}\n")
        del seen[url]
        print(f"OK   {f.relative_to(DIR.parent)}  {len(data) / 1e6:.2f} MB")
    LOOKED.write_text(json.dumps(seen, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    return ok


def main(a):
    sys.stdout.reconfigure(encoding="utf-8")
    DIR.mkdir(exist_ok=True)
    if len(a) >= 2 and a[0] == "look":
        sys.exit(0 if look(a[1:]) else 1)
    if a and a[0] == "get":
        sys.exit(0 if get(a[1:]) else 1)
    if a == ["list"]:
        said = {l.split("\t")[0]: l.rstrip().split("\t") for l in SOURCES.read_text(encoding="utf-8").splitlines()} if SOURCES.exists() else {}
        for f in sorted(DIR.glob("*.pdf")):
            s = said.get(f.name)
            print(f"{f.name}  {f.stat().st_size / 1e6:.2f} MB" + (f"  {s[3]}  {s[4]}" if s else ""))
        return
    sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
