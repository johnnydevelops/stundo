#!/usr/bin/env python3
"""Minimal gettext helper for Stundo translations.

  po.py extract              regenerate app/translations/stundo.pot from ui/*.slint
  po.py merge <lang>         update <lang>.po from the template, keeping translations
  po.py missing <lang>       list untranslated msgids
  po.py fill <lang> <json>   set translations from a JSON object {msgid: msgstr}
                             (keys "ctx\\x04msgid" for strings with a context)
"""
import json, os, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP = os.path.join(ROOT, "app")
TR = os.path.join(APP, "translations")
POT = os.path.join(TR, "stundo.pot")


def unquote(s):
    return json.loads(s)


def quote(s):
    return json.dumps(s, ensure_ascii=False)


def parse(path):
    """Returns [(ctx, msgid, msgstr, comments)] in file order (header first)."""
    entries, cur, field = [], None, None
    def flush():
        if cur is not None:
            entries.append((cur.get("msgctxt"), cur.get("msgid", ""), cur.get("msgstr", ""), cur.get("#", [])))
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if not line.strip():
                flush(); cur, field = None, None
                continue
            if cur is None:
                cur = {}
            if line.startswith("#"):
                cur.setdefault("#", []).append(line)
            elif line.startswith('"'):
                cur[field] += unquote(line)
            else:
                key, _, val = line.partition(" ")
                field = key
                cur[key] = unquote(val)
    flush()
    return entries


def key(ctx, msgid):
    return f"{ctx}\x04{msgid}" if ctx else msgid


def write(path, entries):
    with open(path, "w", encoding="utf-8") as f:
        for ctx, msgid, msgstr, comments in entries:
            for c in comments:
                f.write(c + "\n")
            if ctx:
                f.write(f"msgctxt {quote(ctx)}\n")
            f.write(f"msgid {quote(msgid)}\nmsgstr {quote(msgstr)}\n\n")


def po_path(lang):
    return os.path.join(TR, lang, "LC_MESSAGES", "stundo.po")


def extract():
    # Relative paths, so the template's "#:" references are the same on every machine
    # (and don't contain anyone's home directory).
    ui = os.path.join("app", "ui")
    files = sorted(os.path.join(ui, f) for f in os.listdir(os.path.join(ROOT, ui)) if f.endswith(".slint"))
    subprocess.run(["slint-tr-extractor", "--no-default-translation-context", "-o", POT, *files],
                   check=True, cwd=ROOT)


def merge(lang):
    path = po_path(lang)
    old = {key(c, i): s for c, i, s, _ in parse(path)} if os.path.exists(path) else {}
    out = []
    for ctx, msgid, _, comments in parse(POT):
        if msgid == "" and not ctx:
            header = old.get("", "") or f"Content-Type: text/plain; charset=UTF-8\nLanguage: {lang}\n"
            out.append((None, "", header, []))
            continue
        out.append((ctx, msgid, old.get(key(ctx, msgid), ""), [c for c in comments if c.startswith("#:")]))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    write(path, out)


def missing(lang):
    return [key(c, i) for c, i, s, _ in parse(po_path(lang)) if i and not s]


def fill(lang, mapping):
    entries = parse(po_path(lang))
    out = [(c, i, mapping.get(key(c, i), s), cm) for c, i, s, cm in entries]
    write(po_path(lang), out)


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "extract":
        extract()
    elif cmd == "merge":
        extract(); merge(sys.argv[2])
    elif cmd == "missing":
        print(json.dumps(missing(sys.argv[2]), ensure_ascii=False, indent=1))
    elif cmd == "fill":
        fill(sys.argv[2], json.load(open(sys.argv[3], encoding="utf-8")))
