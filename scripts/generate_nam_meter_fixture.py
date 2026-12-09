"""Tiny deterministic delayed stereo IR fixture for NAM meter observations.

Usage: generate_nam_meter_fixture.py [ROOT], written under ROOT/fixtures/levels/nam-meter, ROOT being
this repository's root by default.
"""
from pathlib import Path
import hashlib, json, struct, sys, wave
root=Path(sys.argv[1]).resolve() if len(sys.argv)>1 else Path(__file__).resolve().parents[1]
folder=root/"fixtures/levels/nam-meter"
folder.mkdir(parents=True,exist_ok=True)
path=folder/"delayed-stereo.wav"
with wave.open(str(path),"wb") as output:
    output.setparams((2,2,48000,16,"NONE","not compressed"))
    for frame in range(16):
        output.writeframesraw(struct.pack("<hh",16384 if frame==0 else 8192 if frame==7 else 0,
            -8192 if frame==0 else 4096 if frame==13 else 0))
# `frames` counts the frames up to the last non-zero one, the response once its final silence is cut.
asset={"path":path.relative_to(root).as_posix(),"sha256":hashlib.sha256(path.read_bytes()).hexdigest(),
       "sampleRate":48000,"channels":2,"frames":14,"cabinet":True}
(folder/"manifest.json").write_text(json.dumps(asset,indent=2)+"\n",encoding="utf-8",newline="\n")
