#!/usr/bin/env python3
"""Turns compiler errors in a log into GitHub annotations, which are readable
without signing in (unlike job logs). Usage: ci_annotate.py <log> [title]"""
import re, sys

log = open(sys.argv[1], encoding="utf-8", errors="replace").read()
log = re.sub(r"\x1b\[[0-9;]*m", "", log)  # drop terminal colors
title = sys.argv[2] if len(sys.argv) > 2 else "build"
blocks = re.findall(r"^(?:error|warning)(?:\[[A-Z0-9]+\])?:.*?(?=\n\n|\Z)", log, re.S | re.M)
blocks = [b for b in blocks if not b.startswith(("warning: build failed", "error: could not compile"))][:10] or [log[-3000:]]
for b in blocks:
    msg = b[:4000].replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    print(f"::error title={title}::{msg}")
