#!/usr/bin/env python3
"""Checks that every @tr("...") string in app/ui has a translation in each .po file.

Usage: python3 scripts/check_translations.py [--list]
  --list   print every UI string (handy when adding a new language)
Exits with 1 if anything is missing.
"""
import pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
UI = ROOT / "app" / "ui"
PO = ROOT / "app" / "translations"

STR = r'"((?:[^"\\]|\\.)*)"'

def ui_strings():
    """Every msgid used in the UI, including the singular of plural forms."""
    found = {}
    for f in sorted(UI.glob("*.slint")):
        for m in re.finditer(r"@tr\(" + STR, f.read_text(encoding="utf-8")):
            found.setdefault(m.group(1), f.name)
    return found

def po_entries(path):
    """msgid -> translated text (for plurals: all forms joined, empty if any is missing)."""
    text = path.read_text(encoding="utf-8")
    entries = {}
    for block in text.split("\n\n"):
        mid = re.search(r"^msgid " + STR, block, re.M)
        if not mid:
            continue
        forms = re.findall(r"^msgstr(?:\[\d+\])? " + STR, block, re.M)
        entries[mid.group(1)] = "|".join(forms) if forms and all(forms) else ""
    return entries

def main():
    strings = ui_strings()
    if "--list" in sys.argv:
        print("\n".join(strings))
        return 0
    failed = False
    for po in sorted(PO.glob("*/LC_MESSAGES/*.po")):
        lang = po.parts[-3]
        entries = po_entries(po)
        missing = [s for s in strings if not entries.get(s)]
        unused = [s for s in entries if s and s not in strings]
        for s in missing:
            print(f"[{lang}] missing: {s!r} (from {strings[s]})")
        for s in unused:
            print(f"[{lang}] unused: {s!r}")
        failed |= bool(missing)
        print(f"[{lang}] {len(strings) - len(missing)}/{len(strings)} translated")
    return 1 if failed else 0

if __name__ == "__main__":
    sys.exit(main())
