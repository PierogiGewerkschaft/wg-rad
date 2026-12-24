#!/usr/bin/env python3
"""Trunk post_build hook: writes the facts about this build into index.html and sw.js.

- index.html gets the uncompressed wasm size. The server only announces the compressed size,
  so the loading bar could not know how far along it is.
- sw.js gets the hash of every file of the release. The service worker uses them to install a
  release completely or not at all, and a changed sw.js is how browsers notice an update.
"""
import base64
import hashlib
import json
import os
from pathlib import Path

DIST = Path(os.environ["TRUNK_STAGING_DIR"])
# Everything needed to start offline; "*" stands for the hash trunk adds. Other files are fetched when they are needed.
FILES = [
    "index.html",
    "gluecksrad-*.js",
    "gluecksrad-*_bg.wasm",
    "initializer*.mjs",
    "manifest.json",
    "icon-192.png",
    "favicon.ico",
]


def find(pattern):
    matches = list(DIST.glob(pattern))
    if len(matches) != 1:
        raise SystemExit(f"expected exactly one {pattern}, found {matches}")
    return matches[0]


def replace(name, placeholder, value):
    path = DIST / name
    text = path.read_text(encoding="utf-8")
    if text.count(placeholder) != 1:
        raise SystemExit(f"{name}: expected {placeholder} exactly once")
    path.write_text(text.replace(placeholder, value), encoding="utf-8")


replace("index.html", '"__WASM_SIZE__"', str(find("gluecksrad-*_bg.wasm").stat().st_size))

files = {}
for pattern in FILES:
    path = find(pattern)
    digest = hashlib.sha384(path.read_bytes()).digest()
    files[path.name] = "sha384-" + base64.b64encode(digest).decode()
listing = json.dumps(files, indent=2)
build_id = hashlib.sha256((listing + (DIST / "sw.js").read_text()).encode()).hexdigest()[:12]
replace("sw.js", '"__BUILD_ID__"', json.dumps(build_id))
replace("sw.js", '"__FILES__"', listing)
