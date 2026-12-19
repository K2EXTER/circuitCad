"""Put the wording changed in the app's style inspector into the code.

The inspector (F12, the field 「文字」) writes `ui-text.tsv` beside the style sheet: one change a line,
`the text in the code<TAB>the text to show` (`\\n` for a new line). The app shows them at once; this script makes them
permanent: every Rust string literal that is exactly the old text (in crates/*/src) becomes the new one, and so does the
Japanese key of the English tables (crates/i18n/en/*.tsv), so the translation stays found. A change whose old text is in
no literal (a `trf!` text with numbers in it, a text put together in the code) is left in the file and named, to be
changed by hand.

    python tools/apply_ui_text.py              # crates/app/assets/ui-text.tsv
    python tools/apply_ui_text.py --dry-run    # only say what would change
    python tools/apply_ui_text.py --file F     # another file (the one beside a sheet given with --style)
"""

import argparse
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def unescape(s):
    return s.replace("\\n", "\n")


def parse(text):
    """The changes of a ui-text.tsv, in order: [(old, new, line)]."""
    out = []
    for line in text.splitlines():
        if line.lstrip().startswith("#") or "\t" not in line:
            continue
        old, new = line.split("\t", 1)
        if old:
            out.append((unescape(old), unescape(new), line))
    return out


def rust_literal(s):
    """The text as written between the quotes of a Rust string literal."""
    return s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t")


def table_key(s):
    """The text as written in the first column of crates/i18n/en/*.tsv."""
    return s.replace("\\", "\\\\").replace("\n", "\\n").replace("\t", "\\t")


def apply(changes, files, tables, dry_run):
    """Change the files; returns {old: (places in code, places in tables)}."""
    count = {old: [0, 0] for old, _, _ in changes}
    for path in files:
        text = path.read_text(encoding="utf-8")
        new_text = text
        for old, new, _ in changes:
            lit = '"' + rust_literal(old) + '"'
            n = new_text.count(lit)
            if n:
                count[old][0] += n
                new_text = new_text.replace(lit, '"' + rust_literal(new) + '"')
        if new_text != text and not dry_run:
            path.write_text(new_text, encoding="utf-8", newline="")
    for path in tables:
        lines = path.read_text(encoding="utf-8").split("\n")
        changed = False
        for i, line in enumerate(lines):
            if line.startswith("#") or "\t" not in line:
                continue
            key, rest = line.split("\t", 1)
            for old, new, _ in changes:
                if key == table_key(old):
                    lines[i] = table_key(new) + "\t" + rest
                    count[old][1] += 1
                    changed = True
        if changed and not dry_run:
            path.write_text("\n".join(lines), encoding="utf-8", newline="")
    return count


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--file", default=str(ROOT / "crates/app/assets/ui-text.tsv"))
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()
    path = pathlib.Path(a.file)
    if not path.is_file():
        print(f"{path} がありません (見た目の調査の窓で文字を書き換えると作られます)")
        return 0
    text = path.read_text(encoding="utf-8")
    changes = parse(text)
    if not changes:
        print("変更はありません")
        return 0
    files = [p for p in sorted(ROOT.glob("crates/*/src/**/*.rs")) if "target" not in p.parts]
    tables = sorted(ROOT.glob("crates/i18n/en/*.tsv"))
    count = apply(changes, files, tables, a.dry_run)
    left = []
    for old, new, line in changes:
        code, table = count[old]
        shown = lambda s: s.replace("\n", "\\n")
        if code:
            print(f"「{shown(old)}」→「{shown(new)}」: コード {code} か所、英訳の表 {table} 行")
        else:
            print(f"「{shown(old)}」: コードにこの文字のままの文がありません (数を埋めた文・組み立てた文)。手で直してください")
            left.append(line)
    if a.dry_run:
        print("(--dry-run: 何も書き換えていません)")
        return 0
    head = [l for l in text.splitlines() if l.lstrip().startswith("#")]
    path.write_text("\n".join(head + left) + "\n" if left else "", encoding="utf-8")
    if not left:
        path.unlink()
    print("ビルドし直すとコードの文になります。英訳の表の鍵も変えたので、訳はそのまま見つかります")
    return 0


if __name__ == "__main__":
    sys.exit(main())
