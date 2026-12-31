"""The readings files of the fitted series (`crates/part-lib/fitfams/*.fam.json`) from the data sheets' tables.

    python tools/fam.py text FILE.pdf PAGES [CHARS]          the pages' text, a page a line ("/" where the PDF breaks the line)
    python tools/fam.py rows FILE.pdf PAGE [START]           the rows of a table: lines that begin alike (or with START), each number
                                                             with its place, to write a recipe's `row`
    python tools/fam.py page FILE.pdf PAGES OUT.png [SCALE]  the pages side by side as a picture (graphs, land patterns)
    python tools/fam.py make RECIPE.json [--pdf FILE.pdf]    write fitfams/<out>.fam.json (and an empty .parts.json for a new one)

A recipe (`tools/fam_recipes/`; mm3z.json is the worked example) is the file to be with the part numbers' differences as a template:

    {"out": "mm3z", "pdf": "mm3z2v4t1-d.pdf", "page": 3,
     "row": "MM3Z{c}T1G {mk} {lo} {nom} {hi} {_} {zzt} ...",     a table's line: {name} takes one word, {_} one that is not needed
     "each": [{"c": "A", "v": 50}, ...],                          instead of pdf/page/row: the part numbers written out
     "let": {"izt": "2 if nom >= 27 else 5"},                     values worked out of the row's
     "family": {...}, "base": {...},                              copied as they are
     "variant": {"key": "=nom", "label": "{nom} V", ...}}         one for each row: "=..." a value worked out, "{name}" a value in a text

A recipe with "fits" instead of "out" (bta16.json is the worked example) makes parts with a file of their own: `fits/<fits>` (a family file,
or the readings of the one part) and an `examples/<part>.part.json` each, whose model `ccad fit` then writes; a variant's "table" goes into
part_tables.json. "package" is what stands after the name in the files' names. Nothing else is to be edited: the library lists the folder.

Words of a row that are numbers are numbers (a typographic minus too); in a text they come as short as they go (5.0 is "5"), and
{name!r} is the word as printed. Then: `cargo test -p part-lib write_fitted_families -- --ignored` fits what changed and writes
the tables of the docs.
"""
import json
import math
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FAMS = ROOT / "crates/part-lib/fitfams"


def dump(o, ind=0):
    """JSON with short lists and objects on one line, as the files are kept."""
    s = json.dumps(o, ensure_ascii=False)
    if len(s) < 150 and (isinstance(o, list) or ind > 2):
        return s
    p = "  " * (ind + 1)
    if isinstance(o, dict):
        return "{\n" + ",\n".join(p + json.dumps(k, ensure_ascii=False) + ": " + dump(v, ind + 1) for k, v in o.items()) + "\n" + "  " * ind + "}"
    if isinstance(o, list):
        if o and all(isinstance(x, list) and len(x) == 2 for x in o):
            return "[" + ", ".join(json.dumps(x) for x in o) + "]"
        return "[\n" + ",\n".join(p + dump(v, ind + 1) for v in o) + "\n" + "  " * ind + "]"
    return s


def pages(spec):
    out = []
    for a in spec.split(","):
        lo, _, hi = a.partition("-")
        out += range(int(lo), int(hi or lo) + 1)
    return out


def page_text(pdf, n):
    import pypdfium2
    return pypdfium2.PdfDocument(str(pdf))[n - 1].get_textpage().get_text_range().replace("\r", "")


def number(word):
    try:
        return float(word.replace("−", "-").replace("–", "-").replace(",", ""))
    except ValueError:
        return None


class Word:
    """A word of a row: its number (or itself) in an expression, short in a text, as printed with !r."""

    def __init__(self, printed):
        self.printed = printed
        self.value = number(printed) if number(printed) is not None else printed

    def __format__(self, spec):
        if isinstance(self.value, float):
            return format(self.value, spec or "g")
        return format(self.value, spec)

    def __repr__(self):
        return self.printed.replace("−", "-")


def short(x):
    """A worked-out number without the tail binary fractions leave (0.7 * 1e-6)."""
    return float(f"{x:.6g}") if isinstance(x, float) else x


def fill(t, words):
    if isinstance(t, dict):
        return {k: fill(v, words) for k, v in t.items()}
    if isinstance(t, list):
        return [fill(v, words) for v in t]
    if isinstance(t, str) and t.startswith("="):
        names = {k: w.value if isinstance(w, Word) else w for k, w in words.items()}
        return short(eval(t[1:], {"__builtins__": {}}, {**names, "round": round, "int": int, "str": str, "min": min, "max": max, "sqrt": math.sqrt, "log": math.log}))
    if isinstance(t, str):
        # ${V} is the file's own, filled when it is read
        keep = t.replace("${", "\0")
        return keep.format(**{k: w if isinstance(w, (Word, str)) else Word(str(w)) for k, w in words.items()}).replace("\0", "${") if "{" in keep else t
    return t


def pattern(row):
    out, seen = [], set()
    for part in row.split():
        rx = ""
        for text, name in re.findall(r"([^{]*)(?:\{(\w+)\})?", part):
            rx += re.escape(text)
            if name == "_":
                rx += r"\S+"
            elif name in seen:
                rx += f"(?P={name})"
            elif name:
                seen.add(name)
                rx += rf"(?P<{name}>\S+?)"
        out.append(rx)
    return re.compile(r"^\s*" + r"\s+".join(out) + r"\s*$", re.M)


def make(recipe_path, pdf=None):
    r = json.loads(Path(recipe_path).read_text(encoding="utf-8"))
    if "each" in r:
        rows = [{k: float(v) if isinstance(v, int) else v for k, v in e.items()} for e in r["each"]]
    else:
        pdf = Path(pdf or r["pdf"])
        if not pdf.exists():
            sys.exit(f"{pdf}: not found (download it, or name it with --pdf)")
        ns = r["page"] if isinstance(r["page"], list) else [r["page"]]
        rows = [{k: Word(v) for k, v in m.groupdict().items()} for n in ns for m in pattern(r["row"]).finditer(page_text(pdf, n))]
        if not rows:
            sys.exit(f"no line of page {r['page']} is like: {r['row']}\n(`fam.py rows` prints the table's lines)")
    variants, names = [], set()
    for words in rows:
        words = dict(words)
        for k, e in r.get("let", {}).items():
            words[k] = fill(e if e.startswith("=") or "{" in e else "=" + e, words)
        v = fill(r["variant"], words)
        name = v["fit"]["name"]
        if name in names:
            sys.exit(f"{name}: two rows of the table give it")
        names.add(name)
        variants.append(v)
    if "fits" in r:
        return singles(r, variants)
    out = {k: r[k] for k in ("family", "base") if k in r}
    if "table" not in out.get("base", {}) and any("table" not in v for v in variants):
        print("note: no `table` (the data sheet's limits): the parts will not be measured against it, and a test asks for it")
    f = FAMS / f"{r['out']}.fam.json"
    text = dump({**out, "variants": variants}) + "\n"
    was = f.read_text(encoding="utf-8") if f.exists() else None
    f.write_text(text, encoding="utf-8", newline="\n")
    parts = FAMS / f"{r['out']}.parts.json"
    if not parts.exists():
        parts.write_text("[]\n", encoding="utf-8", newline="\n")
        print(f'new: add ("{r["out"]}", ...) to FILES in crates/part-lib/src/fitfam.rs')
    print(f"{f.relative_to(ROOT)}: {len(variants)} parts, {'as before' if was == text else 'changed'}: {variants[0]['fit']['name']} .. {variants[-1]['fit']['name']}")


def merged(a, b):
    """`b` laid over `a`, objects field by field (as `fit::family_specs` does)."""
    if isinstance(a, dict) and isinstance(b, dict):
        return {**a, **{k: merged(a[k], v) if k in a else v for k, v in b.items()}}
    return b


def write_json(path, o):
    text = json.dumps(o, ensure_ascii=False, indent=2) + "\n"
    was = path.read_text(encoding="utf-8") if path.exists() else None
    path.write_text(text, encoding="utf-8", newline="\n")
    return was == text


def singles(r, variants):
    """The parts with files of their own: their readings, their part files and their tables."""
    import subprocess
    base, lib = r.get("base", {}), ROOT / "crates/part-lib"
    named = [(v, v["fit"]["name"], v["fit"]["name"].replace("/", "-") + "_" + r["package"]) for v in variants]
    head = {**({"family": r["title"]} if "title" in r else {})}
    if len(named) == 1:
        v, name, part = named[0]
        spec = {"part": part, **merged(base["fit"], v["fit"])}
    else:
        spec = {**head, "base": base["fit"], "variants": [{"part": p, "name": n, **({"vars": v["vars"]} if "vars" in v else {}), **{k: x for k, x in v["fit"].items() if k != "name"}} for v, n, p in named]}
    write_json(lib / "fits" / r["fits"], spec)
    tables = json.loads((lib / "part_tables.json").read_text(encoding="utf-8"))
    for v, name, part in named:
        p = merged(base.get("part", {}), v.get("part", {}))
        pins = p["sim"]["pins"]
        p["sim"] = {"kind": "subckt", "name": name, "text": f".subckt {name} {' '.join('p' + n for n in pins)}\n.ends {name}", **p["sim"]}
        write_json(lib / "examples" / f"{part}.part.json", {"name": name, "category": p.pop("category"), "description": "", **p, "datasheet": merged(base["fit"], v["fit"]).get("url", "")})
        if "table" in v and tables.get(name) != {"table": v["table"]}:
            tables[name] = {"table": v["table"]}
            text = "{\n" + ",\n".join(f'  {json.dumps(k, ensure_ascii=False)}: {{\n    "table": {json.dumps(t["table"], ensure_ascii=False)}\n  }}' for k, t in tables.items()) + "\n}\n"
            (lib / "part_tables.json").write_text(text, encoding="utf-8", newline="\n")
    # the models, by the program's own fit
    cmd = f'fit crates/part-lib/fits/{r["fits"]} dir=crates/part-lib/examples write'
    done = subprocess.run(["cargo", "run", "-q", "-p", "cli", "--", "-c", cmd], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    answer = json.loads(done.stdout.strip().split("\n")[-1]) if done.stdout.strip() else {"ok": False, "error": done.stderr[-600:]}
    if not answer.get("ok"):
        sys.exit(f"ccad fit: {answer.get('error')}")
    for a in answer.get("parts", [answer]):
        for d in a.get("doubts", []):
            print(f"★ {a['part']}: {d}")
    print(f"fits/{r['fits']}: {len(named)} parts in examples/: {named[0][2]} .. {named[-1][2]}")


def rows(pdf, n, start=None):
    lines = [l.strip() for l in page_text(pdf, n).split("\n")]
    if not start:
        # the beginning most lines with four numbers or more share
        cand = [l for l in lines if sum(number(w) is not None for w in l.split()) >= 4]
        heads = {}
        for l in cand:
            for k in (3, 4, 5):
                heads.setdefault(l[:k], []).append(l)
        good = [(len(v) * len(k), k) for k, v in heads.items() if len(v) > 2]
        start = max(good)[1] if good else ""
    hit = [l for l in lines if l.startswith(start) and len(l.split()) > 2]
    for l in hit:
        print(" ".join(f"{i}:{w}" for i, w in enumerate(l.split())))
    print(f"# {len(hit)} lines that begin with {start!r}")


def picture(pdf, spec, out, scale):
    import pypdfium2
    from PIL import Image
    d = pypdfium2.PdfDocument(str(pdf))
    ims = [d[n - 1].render(scale=scale).to_pil() for n in pages(spec)]
    m = Image.new("RGB", (sum(i.width for i in ims), max(i.height for i in ims)), "white")
    x = 0
    for i in ims:
        m.paste(i, (x, 0))
        x += i.width
    m.save(out)
    print(out, m.size)


def main(a):
    sys.stdout.reconfigure(encoding="utf-8")
    if len(a) >= 3 and a[0] == "text":
        for n in pages(a[2]):
            print(f"## p{n}", re.sub(r"\s*\n\s*", " / ", page_text(a[1], n))[: int(a[3]) if len(a) > 3 else None])
    elif len(a) >= 3 and a[0] == "rows":
        rows(a[1], int(a[2]), a[3] if len(a) > 3 else None)
    elif len(a) >= 4 and a[0] == "page":
        picture(a[1], a[2], a[3], float(a[4]) if len(a) > 4 else 1.5)
    elif len(a) >= 2 and a[0] == "make":
        make(a[1], a[a.index("--pdf") + 1] if "--pdf" in a else None)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
