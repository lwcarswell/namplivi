"""Generate deterministic NAM fixtures, their content hashes and the notice of those derived from
NAM Core's example models; no network access.

Usage: generate_model_fixtures.py [ROOT]. The fixtures are written under ROOT/fixtures/models, ROOT
being this repository's root by default. NAM Core's example models are read from this checkout's
`third_party/`, or from the main checkout's when this one has none.
"""
import argparse
import copy
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NAM_CORE_VERSION = "0.6.1"
EXAMPLES = f"third_party/NeuralAmpModelerCore-{NAM_CORE_VERSION}/example_models"
arguments = argparse.ArgumentParser()
arguments.add_argument("root", nargs="?", type=Path, default=ROOT)
TARGET = arguments.parse_args().root.resolve()
OUTPUT = TARGET / "fixtures/models"
OUTPUT.mkdir(parents=True, exist_ok=True)
manifest = {}


def checkout_with(relative):
    """This checkout when it holds `relative`, else the main checkout."""
    listed = subprocess.run(["git", "worktree", "list", "--porcelain"], cwd=ROOT, capture_output=True,
                            text=True, check=True).stdout
    main = Path(listed.split("\n", 1)[0].removeprefix("worktree ").strip())
    for place in (ROOT, main):
        if (place / relative).exists():
            return place
    raise SystemExit(f"neither this checkout nor the main checkout holds {relative}: run scripts/fetch_deps.sh")


SOURCE = checkout_with(EXAMPLES)


def register(name, path):
    base = TARGET if path.is_relative_to(TARGET) else SOURCE
    manifest[name] = {"path": path.relative_to(base).as_posix(),
                      "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}


def linear(name, weights, rate=48000, bias=False, channels=1):
    model = {"version": "0.5.4", "architecture": "Linear", "metadata": {},
             "config": {"receptive_field": len(weights) - int(bias), "bias": bias,
                        "in_channels": channels, "out_channels": channels}, "weights": weights}
    if rate is not None:
        model["sample_rate"] = rate
    path = OUTPUT / (name + ".nam")
    path.write_bytes((json.dumps(model, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n").encode())
    register(name, path)


linear("half-scale", [.5])
linear("bias", [1, .05], bias=True)
linear("fir", [.5, -.25, .125])
linear("unknown-rate", [.5], rate=None)
linear("44100", [.5], rate=44100)
linear("rate-zero", [.5], rate=0)
linear("rate-negative", [.5], rate=-2)
linear("stereo", [.5], channels=2)
linear("modified", [.25])
# Valid ConvNet whose process creates temporary Eigen matrices every block.
# One 1->1 two-tap convolution + bias, then a 1->1 head + bias.
allocating = {"version": "0.5.4", "architecture": "ConvNet", "metadata": {}, "sample_rate": 48000,
              "config": {"channels": 1, "dilations": [1], "batchnorm": False, "activation": "Tanh"},
              "weights": [.5, 0, 0, 1, 0]}
allocating_path = OUTPUT / "allocating-convnet.nam"
allocating_path.write_bytes((json.dumps(allocating, sort_keys=True, separators=(",", ":")) + "\n").encode())
register("allocating-convnet", allocating_path)
upstream = SOURCE / EXAMPLES
for name in ("wavenet", "my_model", "slimmable_wavenet", "A2"):
    register(name, upstream / (name + ".nam"))




# A slimmable container packs several sizes of one model. Size 0 halves what size
# 1 does, so a rendered gain names the size the engine actually loaded. Size 1
# declares neither rate nor metadata: both come from the container.
def sized(weights, rate=48000, metadata=None):
    model = {"version": "0.7.0", "architecture": "Linear",
             "config": {"receptive_field": len(weights), "bias": False, "in_channels": 1, "out_channels": 1},
             "weights": weights}
    if rate is not None:
        model["sample_rate"] = rate
    if metadata is not None:
        model["metadata"] = metadata
    return model


container = {"version": "0.7.0", "architecture": "SlimmableContainer", "sample_rate": 48000,
             "metadata": {"loudness": -26.5, "input_level_dbu": 14.76},
             "config": {"submodels": [{"max_value": 0.5, "model": sized([.25], metadata={"loudness": -24.5})},
                                      {"max_value": 1.0, "model": sized([.5], rate=None)}]},
             "weights": []}
container_path = OUTPUT / "container.nam"
container_path.write_bytes((json.dumps(container, sort_keys=True, separators=(",", ":")) + "\n").encode())
register("container", container_path)


# The example model of NAM Core each architecture's broken copies derive from, when they derive from one.
examples = {"LSTM": "lstm.nam", "WaveNet": "wavenet.nam"}
derived = {}


def invalid(name, model, expected):
    path = OUTPUT / (name + ".nam")
    path.write_bytes((json.dumps(model, sort_keys=True, separators=(",", ":")) + "\n").encode())
    register(name, path)
    manifest[name]["rejection"] = expected
    example = examples.get(model["architecture"])
    if example is not None:
        manifest[name]["origin"] = f"{EXAMPLES}/{example}"
        derived[path.name] = example


models = {"linear": json.loads((OUTPUT / "half-scale.nam").read_bytes()),
          "convnet": allocating,
          "lstm": json.loads((upstream / "lstm.nam").read_bytes()),
          "wavenet": json.loads((upstream / "wavenet.nam").read_bytes())}
for architecture, source in models.items():
    changed = copy.deepcopy(source)
    changed["weights"].pop()
    invalid("truncated-" + architecture, changed, "Number of NAM weights incompatible")

for architecture, field in (("linear", "receptive_field"), ("linear", "in_channels"),
                            ("lstm", "hidden_size"), ("lstm", "num_layers"),
                            ("convnet", "channels")):
    for value in (0, -1):
        changed = copy.deepcopy(models[architecture])
        changed["config"][field] = value
        invalid(f"invalid-{architecture}-{field}-{value}", changed, "NAM dimension out of range")

for architecture in ("convnet", "wavenet"):
    changed = copy.deepcopy(models[architecture])
    config = changed["config"] if architecture == "convnet" else changed["config"]["layers"][0]
    config["dilations"] = []
    invalid("empty-dilations-" + architecture, changed, "NAM configuration array empty")
    changed = copy.deepcopy(models[architecture])
    config = changed["config"] if architecture == "convnet" else changed["config"]["layers"][0]
    config["activation"] = {"type": "PReLU", "negative_slopes": []}
    invalid("empty-prelu-" + architecture, changed, "NAM configuration array empty")

changed = copy.deepcopy(allocating)
changed["config"]["groups"] = 0
invalid("invalid-convnet-groups-zero", changed, "NAM dimension out of range")
changed = copy.deepcopy(models["wavenet"])
changed["config"]["layers"][0]["groups_input"] = 0
invalid("invalid-wavenet-groups-zero", changed, "Invalid NAM dimensions or groups")
for value in (0, -1):
    changed = copy.deepcopy(models["wavenet"])
    changed["config"]["layers"][0]["channels"] = value
    invalid(f"invalid-wavenet-channels-{value}", changed, "WaveNet channels out of range")
notice = [f"These fixtures derive from the example models of NAM Core {NAM_CORE_VERSION}, found in",
          f"{EXAMPLES}/, each changed so that the engine refuses it.",
          "NAM Core is published under the MIT licence, whose text is in THIRD-PARTY-LICENSES.txt",
          "under \"NAM Core\".", ""]
notice += [f"{name}: from {example}" for name, example in sorted(derived.items())]
(OUTPUT / "NOTICE.txt").write_bytes(("\n".join(notice) + "\n").encode())
(OUTPUT / "manifest.json").write_bytes((json.dumps(manifest, ensure_ascii=False, indent=2) + "\n").encode())
print(f"Generated {len(manifest)} fixture references in {OUTPUT}")
