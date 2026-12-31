"""The rows of a series' file (films/*.film.json, varistors/*.var.json, ptcs/*.ptc.json, ...) from the table of its data sheet,
checked while they are read.

    python tools/table.py lines FILE.pdf PAGES [WORD]     the pages' lines as the recipe's `row` sees them (those with WORD)
    python tools/table.py check [RECIPE ...]              read again and compare with the file (all recipes: none named)
    python tools/table.py make RECIPE                     write the rows into the file (its other fields stay as they are)

A recipe (tools/table_recipes/*.json; MKP-X2 is the plain one, R76 has a second table, MF-R three):

    {"out": "crates/part-lib/films/MKP-X2.film.json", "pdf": "e_WIMA_MKP-X2.pdf",      (a PDF of microohm-meter/)
     "page": "2-4",
     "row": "{w} {h} {l} {s} MKX2AW{d:1}{f:3}{p:1}{box:1}00",
                              part of a line (or of lines one below the other): {name} a word, {name:3} three characters of one,
                              {name:#} a number,
                              {_} one that is not needed. Found as often as it is there: two tables side by side are read both
     "join": [{"page": "3-4", "row": "...", "on": ["s", "t"]}],    another table: its words go to the rows whose `on` are alike
     "drop": ["\\\\(\\\\.\\\\d+\\\\)"],    (here or in a join) regular expressions taken out of the text first: inches, a drawing's numbers
                              `row` may be a list: a row the first pattern finds is not looked for with the next
     "note": "...",           why something is skipped
     "let": {"cap": "f / 100 * 10 ** (d - 4)"},                    values worked out, in order
     "skip": "k in ['821K']",                                      rows to leave out
     "check": ["s == {2: 7.5, 3: 10}[p]", "near(ipk, cap * dv, 12)"],   true for every row, else the row is shown and nothing written
     "all": ["count == 101", "steps(cap) < 1.3"],                  true for the table: each name is the list of its values
     "sort": ["cap", "s"],
     "item": ["{part}", ["=vdc", "=cap"]]}                         a row of the file: "=..." a value worked out, "{name}" a text

A check compares two things the maker printed (a part number and its value, a product and its factors, two tables), so a digit
read wrongly or a cell out of its row shows. In `check`, `let` and "=...": near(a, b, percent), code(x) the value of a code of figures
and zeros ("104" is 100000), min, max, round, sqrt, log. In `all` also count, steps(list) (the widest step between neighbours, as a
ratio) and unique(list).
"""
import json
import math
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
from fam import Word, pages, short  # noqa: E402

RECIPES = ROOT / "tools/table_recipes"
DS = ROOT / "target/debug/examples/ds.exe"


def page_lines(pdf, n):
    """The page's lines, each from left to right (`ds text`)."""
    if not DS.exists():
        sys.exit("target/debug/examples/ds.exe is not built: cargo build -p datasheet --example ds")
    p = Path(pdf) if Path(pdf).exists() else ROOT / "microohm-meter" / pdf
    if not p.exists():
        sys.exit(f"{p}: not found (python tools/getds.py)")
    r = subprocess.run([str(DS), "text", str(p), str(n)], capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        sys.exit(r.stderr.strip())
    return [re.sub(r" \[-?\d+\]", " ", l.split(":", 1)[1]).strip() for l in r.stdout.splitlines() if ":" in l]


def pattern(row):
    rx, seen = [], set()
    for part in row.split():
        out = ""
        for text, name, width in re.findall(r"([^{]*)(?:\{(\w+)(?::(\d+|#))?\})?", part):
            out += re.escape(text)
            body = r"[-−]?[\d.,]*\d" if width == "#" else rf"\S{{{width}}}" if width else r"\S+?"
            if name == "_":
                out += body
            elif name in seen:
                out += f"(?P={name})"
            elif name:
                seen.add(name)
                out += f"(?P<{name}>{body})"
        rx.append(out)
    # a word at the pattern's end that takes any text takes all of it
    end = r"(?!\S)" if re.search(r"\{\w+\}$", row) else ""
    return re.compile(r"(?<!\S)" + r"\s+".join(rx) + end)


def near(a, b, percent):
    return abs(a - b) <= abs(b) * percent / 100 + 1e-12


def code(x):
    s = str(int(x)) if isinstance(x, float) else re.sub(r"\D", "", x)
    return float(int(s[:-1]) * 10 ** int(s[-1]))


FUNCS = {"near": near, "code": code, "round": round, "min": min, "max": max, "sqrt": math.sqrt, "log": math.log, "abs": abs, "str": str, "int": int, "float": float}


def value(w):
    return w.value if isinstance(w, Word) else w


def work(expr, words):
    # one namespace: a comprehension in the expression sees the names too
    return eval(expr, {"__builtins__": {}, **FUNCS, **{k: value(w) for k, w in words.items()}})


def whole(x):
    x = short(x) if isinstance(x, float) else x
    return int(x) if isinstance(x, float) and x == int(x) else x


def fill(t, words):
    if isinstance(t, dict):
        return {k: fill(v, words) for k, v in t.items()}
    if isinstance(t, list):
        return [fill(v, words) for v in t]
    if isinstance(t, str) and t.startswith("="):
        v = work(t[1:], words)
        return [whole(x) for x in v] if isinstance(v, (list, tuple)) else whole(v)
    if isinstance(t, str) and "{" in t:
        return t.format(**{k: repr(w) if isinstance(w, Word) else w for k, w in words.items()})
    return t


def found(r, pdf):
    out = []
    for n in pages(str(r["page"])):
        text = "\n".join(page_lines(r.get("pdf", pdf), n))
        for rx in r.get("drop", []):
            text = re.sub(rx, " ", text, flags=re.M)
        for row in r["row"] if isinstance(r["row"], list) else [r["row"]]:
            out += [{**{k: Word(v) for k, v in m.groupdict().items()}, "_row": row} for m in pattern(row).finditer(text)]
    if not out:
        sys.exit(f"page {r['page']}: nothing is like {r['row']!r} (`table.py lines` prints the lines)")
    return out


def read(recipe):
    """The rows of the file to be, or the message of what does not hold."""
    rows, bad = found(recipe, recipe["pdf"]), []
    for j in recipe.get("join", []):
        key = lambda w: tuple(value(w[k]) for k in j["on"])
        other = {}
        for w in found(j, recipe["pdf"]):
            if key(w) in other and other[key(w)]["_row"] != w["_row"]:
                continue  # an earlier pattern found it
            if key(w) in other and [value(x) for x in other[key(w)].values()] != [value(x) for x in w.values()]:
                bad.append(f"{key(w)}: two different lines of page {j['page']}")
            other[key(w)] = w
        for w in rows:
            if key(w) in other:
                w.update({k: v for k, v in other[key(w)].items() if k not in w})
            else:
                w["_missing"] = f"{key(w)} is not in the table of page {j['page']}"
    keep = []
    for w in rows:
        for k, e in recipe.get("let", {}).items():
            try:
                w[k] = fill(e, w) if "{" in e and not re.search(r"[\[(=]|\{\d", e) else work(e, w)
            except KeyError as x:
                w.setdefault("_missing", f"{k}: no {x}")
                break
        if "skip" in recipe and work(recipe["skip"], w):
            continue
        keep.append(w)
        shown = " ".join(repr(x) if isinstance(x, Word) else str(x) for k, x in w.items() if k[0] != "_")
        if "_missing" in w:
            bad.append(f"{shown}\n    {w['_missing']}")
            continue
        for c in recipe.get("check", []):
            if not work(c, w):
                bad.append(f"{shown}\n    not {c}")
    if bad:
        return None, bad
    columns = {k: [value(w[k]) for w in keep] for k in keep[0]}

    def steps(xs):
        xs = sorted(set(xs))
        return max((b / a for a, b in zip(xs, xs[1:])), default=1.0)

    more = {"count": len(keep), "steps": steps, "unique": lambda xs: len(set(xs)) == len(xs), "set": set, "len": len, "sorted": sorted}
    for c in recipe.get("all", []):
        if not work(c, {**columns, **more}):
            bad.append(f"the table: not {c} (count = {len(keep)})")
    keep.sort(key=lambda w: [work(k, w) for k in recipe.get("sort", [])])
    items = [fill(recipe["item"], w) for w in keep]
    names = [json.dumps(i[0] if isinstance(i, list) else i.get("part"), ensure_ascii=False) for i in items]
    bad += [f"{n}: two rows of the table give it" for n in {n for n in names if names.count(n) > 1}]
    return (None if bad else items), bad


def load(name):
    p = Path(name) if name.endswith(".json") else RECIPES / f"{name}.json"
    return p.stem, json.loads(p.read_text(encoding="utf-8"))


def run(name, write):
    name, recipe = load(name)
    items, bad = read(recipe)
    if bad:
        print(f"{name}: {len(bad)} things do not hold; nothing is written")
        print("\n".join("  " + b for b in bad[:20]))
        return False
    f = ROOT / recipe["out"]
    text = f.read_text(encoding="utf-8")
    now = json.loads(text)["rows"]
    if items == now:
        print(f"{name}: {len(items)} rows, as in the file")
        return True
    old, new = [json.dumps(x) for x in now], [json.dumps(x) for x in items]
    print(f"{name}: {len(items)} rows, the file has {len(now)}: {len([x for x in new if x not in old])} new or changed, {len([x for x in old if x not in new])} gone")
    for mark, xs, ys in (("-", old, new), ("+", new, old)):
        print("\n".join(f"  {mark} {x}" for x in [x for x in xs if x not in ys][:5]))
    if not write:
        return False
    head, _ = text.split('"rows": [', 1)
    pad = re.search(r"([ \t]*)$", head).group(1)
    body = ",\n".join(pad * 2 + json.dumps(x, ensure_ascii=False) for x in items)
    f.write_text(f'{head}"rows": [\n{body}\n{pad}]\n}}\n', encoding="utf-8", newline="\n")
    print(f"  written: {recipe['out']}")
    return True


def main(a):
    sys.stdout.reconfigure(encoding="utf-8")
    if len(a) >= 3 and a[0] == "lines":
        for n in pages(a[2]):
            for l in page_lines(a[1], n):
                if len(a) < 4 or a[3] in l:
                    print(f"p{n} {l}")
    elif len(a) == 2 and a[0] == "make":
        sys.exit(0 if run(a[1], True) else 1)
    elif a and a[0] == "check":
        names = a[1:] or sorted(p.stem for p in RECIPES.glob("*.json"))
        sys.exit(0 if all([run(n, False) for n in names]) else 1)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
