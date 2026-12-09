"""Generate the cabinet level fixtures: two unit impulses as 32-bit float mono WAV files, and their
manifest; no network access.

Usage: generate_cabinet_fixtures.py [ROOT]. The fixtures are written under
ROOT/fixtures/levels/cabinet, ROOT being this repository's root by default.

`delta-48000` holds its impulse on frame 0 of 16 frames at 48 kHz; `delta-44100` on frame 48 of 128
frames at 44.1 kHz. A manifest entry's `frames` counts the frames up to the last non-zero one, the
response once its final silence is cut.
"""
import argparse
import hashlib
import json
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
arguments = argparse.ArgumentParser()
arguments.add_argument("root", nargs="?", type=Path, default=ROOT)
TARGET = arguments.parse_args().root.resolve()
folder = TARGET / "fixtures/levels/cabinet"
folder.mkdir(parents=True, exist_ok=True)

IEEE_FLOAT = 3


def float_wav(samples, rate):
    """A mono WAV of 32-bit floats: the RIFF header, a 16-byte `fmt ` chunk and `data`, nothing else."""
    data = struct.pack(f"<{len(samples)}f", *samples)
    fmt = struct.pack("<HHIIHH", IEEE_FLOAT, 1, rate, rate * 4, 4, 32)
    body = b"WAVE" + b"fmt " + struct.pack("<I", len(fmt)) + fmt + b"data" + struct.pack("<I", len(data)) + data
    return b"RIFF" + struct.pack("<I", len(body)) + body


manifest = {}
for rate, length, impulse in ((48000, 16, 0), (44100, 128, 48)):
    name = f"delta-{rate}"
    samples = [0.0] * length
    samples[impulse] = 1.0
    payload = float_wav(samples, rate)
    path = folder / (name + ".wav")
    path.write_bytes(payload)
    manifest[name] = {"path": path.relative_to(TARGET).as_posix(), "sha256": hashlib.sha256(payload).hexdigest(),
                      "sampleRate": rate, "channels": 1, "frames": impulse + 1, "cabinet": True}
(folder / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8", newline="\n")
