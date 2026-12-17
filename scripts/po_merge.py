#!/usr/bin/env python3
"""Rebuilds the Arabic and Indonesian .po files in UI order.

Keeps existing translations, adds new ones from a JSON file and drops strings
the UI no longer uses.

Usage: python3 scripts/po_merge.py [new.json]

new.json maps an English UI string (as written in the .slint file, without
escapes) to its translations, e.g.
  {"Hide course": {"ar": "إخفاء المادة", "id": "Sembunyikan mata kuliah"}}
For plural strings, give a list of forms (Arabic has 6, Indonesian 1).
Every Arabic translation starts with a right-to-left mark (U+200F), so a line that
begins with a Latin course code ("CS 201 ...") is still laid out right to left.
Exits with 1 and names the string if a translation is missing.
"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
UI = ROOT / "app" / "ui"
PO = ROOT / "app" / "translations"
STR = r'"((?:[^"\\]|\\.)*)"'


def unesc(s):
    return s.replace('\\"', '"').replace("\\\\", "\\")


def esc(s):
    return s.replace("\\", "\\\\").replace('"', '\\"')


RLM = "\u200f"


def rtl(s):
    return s if s.startswith(RLM) else RLM + s


def ui_strings():
    """(msgid, plural or None) in order of first use, escaped as in the source."""
    seen, out = set(), []
    for f in sorted(UI.glob("*.slint")):
        text = f.read_text(encoding="utf-8")
        for m in re.finditer(r"@tr\(" + STR + r'(?:\s*\|\s*' + STR + r")?", text):
            if m.group(1) not in seen:
                seen.add(m.group(1))
                out.append((m.group(1), m.group(2)))
    return out


def main():
    new = {}
    if len(sys.argv) > 1:
        raw = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
        new = {esc(k): v for k, v in raw.items()}
    keys = ui_strings()
    ok = True
    for lang in ["ar", "id"]:
        po = PO / lang / "LC_MESSAGES" / "dili-schedule.po"
        blocks = po.read_text(encoding="utf-8").split("\n\n")
        old = {}
        for b in blocks[1:]:
            m = re.search(r"^msgid " + STR, b, re.M)
            if not m:
                continue
            forms = re.findall(r"^msgstr(?:\[\d+\])? " + STR, b, re.M)
            old[m.group(1)] = forms if "msgid_plural" in b else (forms[0] if forms else "")
        out = [blocks[0].rstrip("\n"), ""]
        for key, plural in keys:
            if key in new and lang in new[key]:
                v = new[key][lang]
                v = [esc(x) for x in v] if isinstance(v, list) else esc(v)
            else:
                v = old.get(key)
            if not v:
                print(f"{lang}: missing translation for {unesc(key)!r}")
                ok = False
                continue
            if lang == "ar":
                v = [rtl(x) for x in v] if isinstance(v, list) else rtl(v)
            out.append(f'msgid "{key}"')
            if plural is not None:
                out.append(f'msgid_plural "{plural}"')
                forms = v if isinstance(v, list) else [v]
                out += [f'msgstr[{i}] "{f}"' for i, f in enumerate(forms)]
            else:
                out.append(f'msgstr "{v if isinstance(v, str) else v[0]}"')
            out.append("")
        po.write_text("\n".join(out), encoding="utf-8")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
