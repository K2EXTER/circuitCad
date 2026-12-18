"""Compare the datasheet graph reading (crates/datasheet) before and after a change, on real datasheet figures.

A snapshot holds, for each figure of FIGS:
  curves_<pdf>_<fig>.txt  `ds curves ... points picture`: every curve's points, dashed or not, its name, the labels and the grid
  traces.txt              `ds trace` from page points of tools/ds_compare_cases.tsv: one click on a curve (follow) and
                          both ends given (between), each its points
  times.tsv               each run's time (the best of --repeat)
  accuracy.tsv            (`accuracy NAME`) every figure of every PDF in microohm-meter/ whose curves the PDF draws as
                          lines: `ds accuracy`, the curves read off the picture against those lines (how many matched,
                          the share covered within 1 point, the mean distance there)

Usage:
    python tools/ds_compare.py snapshot before     # build ds (release) from the working tree and run every case
    ... change the code ...
    python tools/ds_compare.py snapshot after
    python tools/ds_compare.py compare before after
    python tools/ds_compare.py cases               # write tools/ds_compare_cases.tsv again from the curves read now
    python tools/ds_compare.py accuracy before     # how right the reading is, on the vector figures (some minutes)
    ... change the code ...
    python tools/ds_compare.py accuracy after
    python tools/ds_compare.py compare before after   # also the accuracy, when both have it

The PDFs are the user's own (microohm-meter/, not in git: makers' datasheets are not ours to hand on); a missing one is
skipped with a note. Snapshots live in target/ds-compare/<name>/ (not in git); the exe is copied there before it runs,
so the next build is not held up.
"""
import argparse
import concurrent.futures
import difflib
import os
import shutil
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "target", "ds-compare")
CASES = os.path.join(ROOT, "tools", "ds_compare_cases.tsv")
PDFS = os.path.join(ROOT, "microohm-meter")

# (pdf, figure, how many curves it has)
FIGS = [
    ("bss138.pdf", 5, 3),
    ("bss138.pdf", 1, 7),
    ("1n4001-d.pdf", 1, 3),
    ("4n35-d.pdf", 7, 4),
    ("4n35-d.pdf", 2, 1),
    ("bat85s.pdf", 1, 4),
    ("AO3400A_ds.pdf", 6, 2),
    ("88748_ss22.pdf", 3, 6),
]

# page points as the axes' values: trace reads follow= and to= in them
IDENTITY = ["xt=0@0,1000@1000", "yt=0@0,1000@1000"]


def build():
    r = subprocess.run(["cargo", "build", "--release", "-p", "datasheet", "--example", "ds"], cwd=ROOT)
    if r.returncode != 0:
        sys.exit("build failed")
    exe = os.path.join(ROOT, "target", "release", "examples", "ds.exe" if os.name == "nt" else "ds")
    return exe


def run(exe, args, repeat):
    best, out = None, ""
    for _ in range(repeat):
        t = time.perf_counter()
        r = subprocess.run([exe] + args, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace")
        dt = time.perf_counter() - t
        out = r.stdout + r.stderr
        best = dt if best is None else min(best, dt)
    return out, best


def figures():
    for pdf, fig, n in FIGS:
        path = os.path.join(PDFS, pdf)
        if not os.path.exists(path):
            print(f"note: {path} is missing, skipped")
            continue
        yield pdf, fig, n, path


def curves_of(text):
    """[(points, dashed, name)] from `ds curves ... points`."""
    out, cur = [], None
    for line in text.splitlines():
        if line.startswith("curve "):
            name = line.split('"')[1] if '"' in line else ""
            cur = [None, ", dashed" in line, name]
            out.append(cur)
        elif line.startswith("  ") and cur is not None and cur[0] is None:
            cur[0] = [tuple(float(v) for v in p.split(",")) for p in line.split()]
    return out


def cases(args):
    exe = build()
    rows = []
    for pdf, fig, _, path in figures():
        text, _ = run(exe, ["curves", path, f"fig={fig}", "points"], 1)
        for pts, _, _ in curves_of(text):
            if not pts or len(pts) < 8:
                continue
            at = lambda f: pts[int(f * (len(pts) - 1))]
            mid, a, b = at(0.5), at(0.25), at(0.75)
            rows.append(f"{pdf}\t{fig}\tfollow\t{mid[0]:.1f},{mid[1]:.1f}")
            rows.append(f"{pdf}\t{fig}\tbetween\t{a[0]:.1f},{a[1]:.1f}\t{b[0]:.1f},{b[1]:.1f}")
    with open(CASES, "w", encoding="utf-8", newline="\n") as f:
        f.write("# pdf\tfig\tkind\tfrom (page points)\tto\n" + "\n".join(rows) + "\n")
    print(f"{len(rows)} cases in {CASES}")


def snapshot(args):
    exe = build()
    dest = os.path.join(OUT, args.name)
    if os.path.isdir(dest):
        shutil.rmtree(dest)
    os.makedirs(dest)
    mine = os.path.join(dest, os.path.basename(exe))
    shutil.copy2(exe, mine)
    times = []
    for pdf, fig, _, path in figures():
        # (`picture`: the reading of the picture is what is compared, also where the page draws its curves as lines)
        text, t = run(mine, ["curves", path, f"fig={fig}", "points", "picture"], args.repeat)
        with open(os.path.join(dest, f"curves_{pdf[:-4]}_{fig}.txt"), "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        times.append(f"curves {pdf} {fig}\t{t:.3f}")
        print(f"curves {pdf} fig {fig}: {t:.2f} s")
    traces = []
    if os.path.exists(CASES):
        for line in open(CASES, encoding="utf-8"):
            if line.startswith("#") or not line.strip():
                continue
            pdf, fig, kind, *pts = line.rstrip("\n").split("\t")
            path = os.path.join(PDFS, pdf)
            if not os.path.exists(path):
                continue
            a = ["trace", path, f"fig={fig}"] + IDENTITY + ["follow=" + pts[0].replace(",", ":")]
            if kind == "between":
                a.append("to=" + pts[1].replace(",", ":"))
            text, t = run(mine, a, args.repeat)
            key = f"{kind} {pdf} {fig} {' '.join(pts)}"
            traces.append(f"== {key}\n" + "\n".join(l for l in text.splitlines() if not l.startswith("# fig")) + "\n")
            times.append(f"{key}\t{t:.3f}")
        print(f"{len(traces)} traces")
    else:
        print(f"note: no {CASES} (python tools/ds_compare.py cases): no traces")
    with open(os.path.join(dest, "traces.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("".join(traces))
    with open(os.path.join(dest, "times.tsv"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(times) + "\n")
    os.remove(mine)
    print(f"snapshot in {dest}")


def accuracy(args):
    exe = build()
    dest = os.path.join(OUT, args.name)
    os.makedirs(dest, exist_ok=True)
    mine = os.path.join(dest, "acc-" + os.path.basename(exe))
    shutil.copy2(exe, mine)
    pdfs = sorted(f for f in os.listdir(PDFS) if f.lower().endswith(".pdf"))

    def one(pdf):
        try:
            r = subprocess.run([mine, "accuracy", os.path.join(PDFS, pdf)], cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=args.timeout)
            return pdf, [l for l in r.stdout.splitlines() if l.startswith("fig ")]
        except subprocess.TimeoutExpired:
            return pdf, ["# timed out"]

    lines = []
    t = time.perf_counter()
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for pdf, found in pool.map(one, pdfs):
            lines += [f"{pdf}\t{l}" for l in found]
            if found:
                print(f"{pdf}: {len(found)} figure(s)")
    os.remove(mine)
    with open(os.path.join(dest, "accuracy.tsv"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(summary(lines))
    print(f"accuracy of {len(pdfs)} PDFs in {time.perf_counter() - t:.0f} s: {os.path.join(dest, 'accuracy.tsv')}")


def acc_rows(lines):
    rows = {}
    for l in lines:
        if "\t" not in l or "# timed out" in l:
            continue
        parts = l.split("\t")
        key = f"{parts[0]} {parts[1]}"
        rows[key] = {p.split(" ", 1)[0]: float(p.split(" ", 1)[1]) for p in parts[3:]}
    return rows


# a figure of more lines than this is one line a sample (TI's "62 Channels"): its lines are not read one by one, and
# are summed apart
MANY = 15


def summary(lines):
    rows = acc_rows(lines)
    many = {k: r for k, r in rows.items() if r["truth"] > MANY}
    rows = {k: r for k, r in rows.items() if r["truth"] <= MANY}
    return one_summary(rows) + f"; and {len(many)} figures of over {MANY} lines (one a sample): {one_summary(many)}"


def one_summary(rows):
    if not rows:
        return "no vector figures"
    tot = lambda k: sum(r[k] for r in rows.values())
    cover = sum(r["cover"] * r["truth"] for r in rows.values()) / max(tot("truth"), 1)
    mean = sum(r["mean"] * r["truth"] for r in rows.values()) / max(tot("truth"), 1)
    return f"{len(rows)} figures: {int(tot('truth'))} curves, matched {int(tot('matched'))}, extra {int(tot('extra'))}, covered {cover:.3f}, mean off {mean:.3f} pt"


def compare_accuracy(a, b, lines_shown):
    fa, fb = os.path.join(a, "accuracy.tsv"), os.path.join(b, "accuracy.tsv")
    if not (os.path.exists(fa) and os.path.exists(fb)):
        return True
    la, lb = open(fa, encoding="utf-8").read().splitlines(), open(fb, encoding="utf-8").read().splitlines()
    print(f"accuracy: {summary(la)}\n       -> {summary(lb)}")
    ra, rb = acc_rows(la), acc_rows(lb)
    shown = 0
    for k in sorted(set(ra) & set(rb)):
        x, y = ra[k], rb[k]
        if x["matched"] != y["matched"] or x["extra"] != y["extra"] or abs(x["cover"] - y["cover"]) > 0.02 or abs(x["mean"] - y["mean"]) > 0.02:
            if shown < lines_shown:
                print(f"  {k}: matched {int(x['matched'])}->{int(y['matched'])} of {int(y['truth'])}, extra {int(x['extra'])}->{int(y['extra'])}, cover {x['cover']:.3f}->{y['cover']:.3f}, mean {x['mean']:.3f}->{y['mean']:.3f}")
            shown += 1
    if shown > lines_shown:
        print(f"  ... {shown - lines_shown} more figures changed")
    for k in sorted(set(ra) ^ set(rb)):
        print(f"  {k}: only in {'before' if k in ra else 'after'}")
    return la == lb


def compare(args):
    a, b = os.path.join(OUT, args.a), os.path.join(OUT, args.b)
    same = True
    expected = {f"curves_{p[:-4]}_{f}.txt": n for p, f, n in FIGS}
    for name in sorted(set(os.listdir(a)) | set(os.listdir(b))):
        if name in ("times.tsv", "accuracy.tsv"):
            continue
        ta = open(os.path.join(a, name), encoding="utf-8").read() if os.path.exists(os.path.join(a, name)) else ""
        tb = open(os.path.join(b, name), encoding="utf-8").read() if os.path.exists(os.path.join(b, name)) else ""
        if name in expected:
            ca, cb = curves_of(ta), curves_of(tb)
            named = lambda cs: sum(1 for c in cs if c[2])
            print(f"{name[7:-4]:<18} curves {len(ca)} -> {len(cb)} (of {expected[name]}), named {named(ca)} -> {named(cb)}" + ("" if ta == tb else "   CHANGED"))
        elif ta != tb:
            print(f"{name}: CHANGED")
        if ta != tb:
            same = False
            diff = list(difflib.unified_diff(ta.splitlines(), tb.splitlines(), args.a, args.b, n=0, lineterm=""))
            for line in diff[: args.lines]:
                print("    " + (line if len(line) < 200 else line[:200] + " ..."))
            if len(diff) > args.lines:
                print(f"    ... {len(diff) - args.lines} more lines")
    # times
    load = lambda d: dict(l.rsplit("\t", 1) for l in open(os.path.join(d, "times.tsv"), encoding="utf-8") if "\t" in l)
    ta, tb = load(a), load(b)
    tot_a = sum(float(ta[k]) for k in ta if k in tb)
    tot_b = sum(float(tb[k]) for k in tb if k in ta)
    print(f"time: {tot_a:.2f} s -> {tot_b:.2f} s")
    for k in ta:
        if k in tb and float(tb[k]) > float(ta[k]) * (1 + args.time_share) and float(tb[k]) - float(ta[k]) > 0.05:
            print(f"  slower: {k} {float(ta[k]):.2f} -> {float(tb[k]):.2f} s")
    same = compare_accuracy(a, b, args.lines) and same
    print("same answers" if same else "answers changed")
    return 0 if same else 1


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("snapshot")
    s.add_argument("name")
    s.add_argument("--repeat", type=int, default=1, help="runs per case, the best time kept (default 1)")
    c = sub.add_parser("compare")
    c.add_argument("a")
    c.add_argument("b")
    c.add_argument("--lines", type=int, default=20, help="diff lines shown per file (default 20)")
    c.add_argument("--time-share", type=float, default=0.3, help="report a case slower by more than this share (0.3)")
    sub.add_parser("cases")
    x = sub.add_parser("accuracy")
    x.add_argument("name")
    x.add_argument("--jobs", type=int, default=4, help="PDFs at once (default 4)")
    x.add_argument("--timeout", type=float, default=600, help="seconds a PDF may take (default 600)")
    args = ap.parse_args()
    if args.cmd == "snapshot":
        snapshot(args)
    elif args.cmd == "compare":
        sys.exit(compare(args))
    elif args.cmd == "accuracy":
        accuracy(args)
    else:
        cases(args)


if __name__ == "__main__":
    main()
