"""Bring the parts in the shipped samples (docs/examples/*.schjson, *.ccproj) up to the bundled library.

A placed part carries a copy of its library part, so a model corrected in crates/part-lib/examples does not reach the samples by
itself, and a new user who opens one is told that its parts are old. The test `the_samples_have_the_parts_of_the_library` fails then.

    python tools/sync_samples.py --list     what would change
    python tools/sync_samples.py            write the files

What is taken is decided by part_lib::placed (every wire stays on its pin); only the parts' `custom` and `footprint` are written, the
rest of each file stays as it is. The samples' answers can change with the models: compare them before and after
(tools/sim_compare.py) and run the tests of the app.
"""
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXAMPLES = os.path.join(ROOT, "docs", "examples")


def find(doc, pointer):
    for key in pointer.strip("/").split("/"):
        doc = doc[int(key)] if isinstance(doc, list) else doc[key]
    return doc


def ordered(new, old):
    """`new` with its keys in the order the file has them (the files are written in two orders), so that only real changes show."""
    if isinstance(new, dict) and isinstance(old, dict):
        keys = [k for k in old if k in new] + [k for k in new if k not in old]
        return {k: ordered(new[k], old.get(k)) for k in keys}
    if isinstance(new, list) and isinstance(old, list):
        return [ordered(n, old[i] if i < len(old) else None) for i, n in enumerate(new)]
    return new


def main():
    out = os.path.join(ROOT, "target", "sample_parts.json")
    env = dict(os.environ, SAMPLE_PARTS_OUT=out)
    cmd = ["cargo", "test", "-q", "-p", "app", "write_sample_parts", "--", "--ignored"]
    if subprocess.run(cmd, cwd=ROOT, env=env, stdout=subprocess.DEVNULL).returncode:
        sys.exit("the test write_sample_parts failed")
    with open(out, encoding="utf-8") as f:
        found = json.load(f)
    files = {}
    for c in found["changes"]:
        files.setdefault(c["file"], []).append(c)
    for name, changes in sorted(files.items()):
        path = os.path.join(EXAMPLES, name)
        with open(path, encoding="utf-8", newline="") as f:
            text = f.read()
        doc = json.loads(text)
        for c in changes:
            part = find(doc, c["at"])
            custom = json.loads(c["custom"])
            print(f"{name}  {c['refdes']}  {custom['name']}")
            part["custom"] = ordered(custom, part["custom"])
            if c["footprint"] != c["footprint_was"]:
                print(f"    footprint {c['footprint_was']} -> {c['footprint']}")
                part["footprint"] = c["footprint"]
        if "--list" in sys.argv:
            continue
        second = text.split("\n")[1]
        new = json.dumps(doc, indent=len(second) - len(second.lstrip(" ")), ensure_ascii=False) + ("\n" if text.endswith("\n") else "")
        with open(path, "w", encoding="utf-8", newline="") as f:
            f.write(new.replace("\n", "\r\n") if "\r\n" in text else new)
    for n in found["notes"]:
        print("note:", n)
    print(f"{len(found['changes'])} parts in {len(files)} files")


if __name__ == "__main__":
    main()
