"""Deterministic tiny NAM output fixtures; no network or upstream source changes.

Usage: generate_nam_output_fixtures.py [ROOT], written under ROOT/fixtures/levels/nam-output, ROOT
being this repository's root by default.
"""
import hashlib
import json
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[1]
folder = root / "fixtures/levels/nam-output"
folder.mkdir(parents=True, exist_ok=True)
manifest = {}
levels = {"minus30": {"loudness": -30, "input_level_dbu": 12.3, "output_level_dbu": -2.5},
          "minus18": {"loudness": -18}, "minus6": {"loudness": -6},
          "upper": {"loudness": -78}, "lower": {"loudness": 42},
          "too-high": {"loudness": -78.01}, "too-low": {"loudness": 42.01},
          "null": {"loudness": None}, "absent": {}, "metadata-null": None,
          "bad-string": {"loudness": "unknown"}, "bad-bool": {"loudness": True},
          "bad-metadata": [], "bad-input": {"loudness": -30, "input_level_dbu": "12"},
          "bad-output": {"loudness": -30, "output_level_dbu": []}}
for name, metadata in levels.items():
    model = {"architecture": "Linear", "config": {"bias": False, "in_channels": 1, "out_channels": 1, "receptive_field": 1},
             "metadata": metadata, "sample_rate": 48000, "version": "0.5.4", "weights": [0.5]}
    payload = (json.dumps(model, sort_keys=True, separators=(",", ":")) + "\n").encode()
    path = folder / (name + ".nam")
    path.write_bytes(payload)
    manifest[name] = {"path": path.relative_to(root).as_posix(), "sha256": hashlib.sha256(payload).hexdigest()}
(folder / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8", newline="\n")
