#!/usr/bin/env python
"""Writes the licence texts and copyright notices of what Namplivi is built with on this machine's
system, from the components' own sources on this machine: THIRD-PARTY-LICENSES.txt for Windows,
its executable, its engine (NampliviEngine.dll) and its VST3 plugin; THIRD-PARTY-LICENSES-macOS.txt
for the Mac, its application, its engine (libNampliviEngine.dylib) and its VST3 and Audio Unit
plugins, which the Mac's release ships under the name THIRD-PARTY-LICENSES.txt.

  python -I -X utf8 scripts/licences.py          writes the file
  python -I -X utf8 scripts/licences.py check    says whether the tracked file is still the one it writes
  python -I -X utf8 scripts/licences.py write --output <file>
                                               writes that file instead, for the tool's own tests

Each system's file is written on that system, from its own build: the engine's build and Rust's
library are the machine's.

The components are those of the About window for that system, read in
`crates/namplivi-core/src/about.rs`, in its order, under the same name and the same licence. The
tool refuses to write when the crates the list names are not those Cargo links for that system, or
when the C++ components it names are not those the engine's build compiles.

What the engine's build compiles is read in the dependency log of its last Release build
(`build/cmake/Release/.ninja_deps`): every file the compiler read for an object of the engine or
of the plugin. The build and `third_party/` are this checkout's when it has them, the main
checkout's otherwise; `third_party/` must hold the versions `scripts/fetch_deps.sh` pins.
A file under `third_party/JUCE/` belongs to the library JUCE's own bill of materials
(`JUCE.spdx.json`) says is vendored there, or to JUCE; a file of Namplivi's own `engine/` or
`plugin/` whose first comment holds a copyright notice is borrowed code, which `BORROWED` names. The compiler's and
Windows' own headers are the toolchain's, not components.

Where each text comes from:

- a crate: the licence files at the root of its package, as Cargo unpacked it; for a crate fetched
  by git, at the root of its repository when its own folder has none;
- a crate packaged without any: the file kept in `scripts/licences/<name>-<version>/`, copied from the
  crate's repository at that version. Another version is refused until its file is there;
- wxWidgets and the libraries built into it: the folder `WXWIDGETS_DIR` names, set in the
  environment or else in `.cargo/config.toml`;
- Prism and the code built into it: the sources `prism-sys` ships;
- Rust's standard library: the copyright file of the installed toolchain, its part on the library's
  own files and the notices of the crates built into the library for the system's target. A crate
  built into it that the file leaves out (on the Mac, those of its backtraces) takes the files kept
  in `scripts/licences/<name>-<version>/`, at the version of the library's own `Cargo.lock`, which
  the toolchain's `rust-src` component carries;
- the C++ components: the files `NOT_CRATES` names under `third_party/`, the first comment of a
  source file that carries its notice, or a file kept in `scripts/licences/`: the GNU GPL 3.0 the
  ASIO SDK is taken under, and the MIT text JSON for Modern C++ declares in its header by SPDX lines
  only, with the copyright of those lines. JUCE is taken under the GNU AGPL 3.0, the text of
  `LICENSE`.

How the file is laid out, after the list of the components:

- each distinct licence text once, numbered, then the components it covers, each with the
  copyright notices its own files carry. The notices are the lines that state a copyright or an
  author; they are taken out of the text and listed under the component;
- two files are the same text when their words match once the notices, the layout (spaces, line
  breaks, Markdown and comment marks, punctuation, case, `https` for `http`), a short title at the
  top and the line "END OF TERMS AND CONDITIONS" are set aside. Any other word keeps its own text;
- a text that holds another one whole, paragraph for paragraph, refers to it instead of repeating
  it: a file giving two licences one after the other, or the Apache licence with its appendix;
- a paragraph longer than `REPEAT_MIN_CHARS` already given word for word above, in the same text or
  in another, is named instead of given again: the clauses distinct licences share;
- then each component: its crates or its version, where it is built in, the numbers of its texts
  and its notice files (NOTICE, AUTHORS, COPYRIGHT, PATENTS), in full; a notice file another
  component already gave is named, not repeated.

Run it after any change to the list, to a dependency's version, to the wxDragon version, to the
toolchain, to a pinned C++ library or to what the engine's build compiles. A test holds the file
against what this tool writes: it walks Cargo's tree by the same rule as `linked` here, with the
same target and the same headings of the file, so a change to one goes to the other.
Nothing is asked of a network. The file holds no path of the machine that writes it.
"""

import html
import json
import os
import re
import struct
import subprocess
import sys
import textwrap
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ABOUT = os.path.join(ROOT, "crates", "namplivi-core", "src", "about.rs")
KEPT = os.path.join(ROOT, "scripts", "licences")
CARGO_CONFIG = os.path.join(ROOT, ".cargo", "config.toml")
FETCH_DEPS = os.path.join(ROOT, "scripts", "fetch_deps.sh")
# Seconds a command of Cargo's or the compiler's may take: none asks a network.
CEILING = 120
OURS = ("namplivi", "namplivi-core")

# The headings of the file. No text may hold a line that starts like one.
TEXT = "=== Text "
COMPONENT = "=== Component: "
COVERS = "--- Covers: "
NOTICE = "--- Notice: "
# A text may hold a line of dashes or equal signs of its own, as LLVM's exception does: only these
# four starts are refused.
HEADINGS = (TEXT, COMPONENT, COVERS, NOTICE)

# What a licence file of a package is named after, whatever its case and its extension.
LICENCE_NAMES = ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "UNLICENSE", "NOTICE", "AUTHORS")
# Of those, the files that are not a licence but a notice the component's own: given in full.
NOTICE_NAMES = ("NOTICE", "AUTHORS", "COPYRIGHT", "PATENTS")

# The engine's build, under a checkout.
BUILD = os.path.join("build", "cmake", "Release")
# The objects of what is shipped, by the folder of their CMake targets: the engine's library and
# the plugin.
SHIPPED = {
    "NampliviEngine": "engine",
    "NampliviNam": "plugin",
    "NampliviPlugin": "plugin",
    "NampliviPluginEngine": "plugin",
    "NampliviPlugin_VST3": "plugin",
}

HEAD_WINDOWS = """Third-party licences of Namplivi

Namplivi for Windows, its executable, its engine (NampliviEngine.dll) and its
VST3 plugin, is built with the components listed below. Each keeps its own
licence, as its authors publish it.
"""

HEAD_MAC = """Third-party licences of Namplivi

Namplivi for macOS, its application, its engine (libNampliviEngine.dylib) and
its VST3 and Audio Unit plugins, is built with the components listed below.
Each keeps its own licence, as its authors publish it.
"""

# What differs between the systems: the list's name for the system in about.rs, Cargo's target,
# the tracked file, the compiler's objects, the plugin's targets and what the file says.
SYSTEMS = {
    "windows": {
        "about": "WINDOWS",
        "target": "x86_64-pc-windows-msvc",
        "output": os.path.join(ROOT, "THIRD-PARTY-LICENSES.txt"),
        "object": ".obj",
        "shipped": SHIPPED,
        "where": {
            ("engine",): "In the engine, NampliviEngine.dll.",
            ("plugin",): "In the plugin, Namplivi.vst3.",
            ("engine", "plugin"): "In the engine, NampliviEngine.dll, and in the plugin, Namplivi.vst3.",
        },
        "head": HEAD_WINDOWS,
    },
    "macos": {
        "about": "MAC",
        "target": "aarch64-apple-darwin",
        "output": os.path.join(ROOT, "THIRD-PARTY-LICENSES-macOS.txt"),
        "object": ".o",
        "shipped": {**SHIPPED, "NampliviPlugin_AU": "plugin"},
        "where": {
            ("engine",): "In the engine, libNampliviEngine.dylib.",
            ("plugin",): "In the plugins, Namplivi.vst3 and Namplivi.component.",
            ("engine", "plugin"): "In the engine, libNampliviEngine.dylib, and in the plugins, "
                                  "Namplivi.vst3 and Namplivi.component.",
        },
        "head": HEAD_MAC,
    },
}


def host_system():
    """The system whose file this machine writes: its build and Rust's library are this system's."""
    return "macos" if sys.platform == "darwin" else "windows"
# The component of a library JUCE's bill of materials names, when the list calls it otherwise.
JUCE_NAMES = {
    "pslextensions": "PreSonus Plug-In Extensions", "jpeglib": "IJG JPEG library",
    "AudioUnitSDK": "Audio Unit SDK",
}
# The files of Namplivi's `engine/` and `plugin/` that carry another's notice: the component they
# come from.
BORROWED = {
    "engine/effects/noise_gate.cpp": "TONE3000 plugin",
    "engine/effects/tone_stack.cpp": "Neural Amp Modeler plugin",
    "engine/effects/compressor.cpp": "JUCE",
    "engine/effects/reverb.cpp": "JUCE",
}

# The components that are not crates: where their texts are, and what the file says of them. A
# source is (root, path): under wxWidgets' sources ("wx"), Prism's ("prism"), `third_party/`
# ("tp"), this repository ("repo") or `scripts/licences/` ("kept"); "header" takes the first comments
# of a source file of the repository or of `third_party/` ("repo-header", "tp-header"), "header1"
# its first block comment only, "header-notice" the same given as a notice; "notice"
# marks a file given whole as a notice whatever its name. Rust's library ("rust") is read apart.
# `native` marks the components of the engine and the plugin, which the build is checked against.
NOT_CRATES = {
    "wxWidgets": {"sources": [("wx", "docs/licence.txt"), ("wx", "docs/lgpl.txt")]},
    "zlib": {
        "sources": [("wx", "src/zlib/LICENSE"), ("tp", "JUCE/modules/juce_core/zip/zlib/LICENSE")],
        "notes": ["Built into wxWidgets, and into JUCE."],
        "native": True,
        # wxWidgets' build for the Mac takes the system's zlib.
        "macos": {
            "sources": [("tp", "JUCE/modules/juce_core/zip/zlib/LICENSE")],
            "notes": ["Built into JUCE."],
        },
    },
    "libpng": {
        "sources": [
            ("wx", "src/png/LICENSE"),
            ("tp", "JUCE/modules/juce_graphics/image_formats/pnglib/LICENSE"),
        ],
        "notes": ["Built into wxWidgets, and into JUCE."],
        "native": True,
    },
    "Expat": {"sources": [("wx", "src/expat/expat/COPYING")], "notes": ["Built into wxWidgets."]},
    "NanoSVG": {"sources": [("wx", "3rdparty/nanosvg/LICENSE.txt")], "notes": ["Built into wxWidgets."]},
    "Prism": {
        "sources": [("prism", "LICENSE"), ("prism", "NOTICE")],
        "notes": ["Built into the crate prism-sys."],
    },
    "fmt": {"sources": [("prism", "LICENSES/fmt/LICENSE")], "notes": ["Built into Prism."]},
    "Highway": {"sources": [("prism", "LICENSES/highway/LICENSE")], "notes": ["Built into Prism."]},
    "simdutf": {"sources": [("prism", "LICENSES/simdutf/apache-2.0.txt")], "notes": ["Built into Prism."]},
    "concurrentqueue": {
        "sources": [("prism", "LICENSES/concurrentqueue/LICENSE.md")],
        "notes": ["Built into Prism."],
    },
    "dr_wav": {"sources": [("prism", "LICENSES/dr_wav/LICENSE")], "notes": ["Built into Prism."]},
    "moderncom": {
        "sources": [("prism", "LICENSES/moderncom/LICENSE"), ("prism", "LICENSES/moderncom/AUTHORS.md")],
        "notes": ["Built into Prism."],
    },
    "NVDA controller client": {
        "sources": [("prism", "NOTICE"), ("prism", "LICENSES/nvdaController/lgpl-2.1.txt")],
        "notes": ["Built into Prism, whose notice says under which licence."],
    },
    "NVGT": {"sources": [("prism", "LICENSES/nvgt/LICENSE.md")], "notes": ["Built into Prism."]},
    "Rust standard library": {"sources": [("rust", "")]},
    "JUCE": {
        "sources": [("repo", "LICENSE"), ("tp-notice", "JUCE/LICENSE.md")],
        "notes": [
            "JUCE is offered under the GNU AGPL 3.0 or a commercial licence: Namplivi takes it under "
            "the GNU AGPL 3.0. The engine's compressor and reverb are adapted from JUCE's.",
        ],
        "native": True,
    },
    "ASIO SDK": {
        "sources": [
            ("tp", "JUCE/modules/juce_audio_devices/native/asio/LICENSE.txt"),
            ("kept", "gpl-3.0.txt"),
        ],
        "notes": [
            "Built into JUCE. The ASIO SDK is offered under Steinberg's ASIO licence or the GNU GPL "
            "3.0: Namplivi takes it under the GNU GPL 3.0. ASIO is a trademark of Steinberg Media "
            "Technologies GmbH.",
        ],
        "native": True,
    },
    "VST3 SDK": {
        "sources": [("tp", "JUCE/modules/juce_audio_processors_headless/format_types/VST3_SDK/LICENSE.txt")],
        "notes": ["Built into JUCE. VST is a trademark of Steinberg Media Technologies GmbH."],
        "native": True,
    },
    "PreSonus Plug-In Extensions": {
        "sources": [(
            "tp-header",
            "JUCE/modules/juce_audio_processors_headless/format_types/pslextensions/ipslcontextinfo.h",
        )],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "Audio Unit SDK": {
        "sources": [
            ("tp", "JUCE/modules/juce_audio_plugin_client/AU/AudioUnitSDK/LICENSE.txt"),
            ("tp-header-notice", "JUCE/modules/juce_audio_plugin_client/AU/AudioUnitSDK/AUBase.cpp"),
        ],
        "notes": ["Built into JUCE's Audio Unit plugin."],
        "native": True,
    },
    "HarfBuzz": {
        "sources": [("tp", "JUCE/modules/juce_graphics/fonts/harfbuzz/COPYING")],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "SheenBidi": {
        "sources": [("tp", "JUCE/modules/juce_graphics/unicode/sheenbidi/LICENSE")],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "LunaSVG": {
        "sources": [("tp", "JUCE/modules/juce_graphics/drawables/lunasvg/LICENSE")],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "PlutoVG": {
        "sources": [("tp", "JUCE/modules/juce_graphics/drawables/lunasvg/plutovg/LICENSE")],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "IJG JPEG library": {
        "sources": [("tp", "JUCE/modules/juce_graphics/image_formats/jpglib/README")],
        "notes": ["Built into JUCE. Its licence is the legal part of its README."],
        "native": True,
    },
    "libwebp": {
        "sources": [
            ("tp", "JUCE/modules/juce_graphics/image_formats/libwebp/COPYING"),
            ("tp", "JUCE/modules/juce_graphics/image_formats/libwebp/PATENTS"),
            ("tp", "JUCE/modules/juce_graphics/image_formats/libwebp/AUTHORS"),
        ],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "FLAC": {
        "sources": [("tp", "JUCE/modules/juce_audio_formats/codecs/flac/Flac Licence.txt")],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "libogg": {
        "sources": [("tp", "JUCE/modules/juce_audio_formats/codecs/ogg/COPYING")],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "libvorbis": {
        "sources": [
            ("tp", "JUCE/modules/juce_audio_formats/codecs/vorbis/COPYING"),
            ("tp", "JUCE/modules/juce_audio_formats/codecs/vorbis/AUTHORS"),
        ],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "Opus": {
        "sources": [
            ("tp", "JUCE/modules/juce_audio_formats/codecs/opus/opus/COPYING"),
            ("tp-notice", "JUCE/modules/juce_audio_formats/codecs/opus/opus/LICENSE_PLEASE_READ.txt"),
        ],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "opusfile": {
        "sources": [("tp", "JUCE/modules/juce_audio_formats/codecs/opus/opusfile/COPYING")],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "libopusenc": {
        "sources": [("tp", "JUCE/modules/juce_audio_formats/codecs/opus/libopusenc/COPYING")],
        "notes": ["Built into JUCE."],
        "native": True,
    },
    "NAM Core": {
        "sources": [("tp", "{nam}/LICENSE")],
        "notes": ["NeuralAmpModelerCore, the library that runs the models."],
        "native": True,
    },
    "JSON for Modern C++": {
        "sources": [("kept", "json-3.12.0/LICENSE.MIT")],
        "notes": ["Built into NAM Core."],
        "native": True,
    },
    "Eigen": {
        "sources": [
            ("tp", "eigen/COPYING.MPL2"),
            ("tp", "eigen/COPYING.BSD"),
            ("tp", "eigen/COPYING.APACHE"),
            ("tp", "eigen/COPYING.MINPACK"),
            ("tp-notice", "eigen/COPYING.README"),
        ],
        "native": True,
    },
    "AudioDSPTools": {
        "sources": [
            ("tp", "AudioDSPTools/LICENSE"),
            ("tp-header", "AudioDSPTools/dsp/ResamplingContainer/ResamplingContainer.h"),
            ("tp-header", "AudioDSPTools/dsp/ResamplingContainer/Dependencies/LanczosResampler.h"),
            ("tp-header1", "AudioDSPTools/dsp/ResamplingContainer/Dependencies/WDL/heapbuf.h"),
            ("tp-header1", "AudioDSPTools/dsp/ResamplingContainer/Dependencies/WDL/ptrlist.h"),
        ],
        "notes": [
            "Its resampling container, with the code of iPlug 2 and of Cockos WDL it carries under "
            "their zlib-style licence, and its Lanczos resampler, which its author allows under MIT "
            "terms. The engine's tone stack also ports its recursive linear filter.",
        ],
        "native": True,
    },
    "Neural Amp Modeler plugin": {
        "sources": [("repo-header", "engine/effects/tone_stack.cpp")],
        "notes": ["The engine's tone stack is ported from the plugin's."],
        "native": True,
    },
    "TONE3000 plugin": {
        "sources": [("repo-header", "engine/effects/noise_gate.cpp")],
        "notes": ["The engine's noise gate is ported from the plugin's."],
        "native": True,
    },
}

# The crates of Rust's library for the target, by what they are to the executable: the library's
# own, which its copyright file covers as a whole, and those no executable of Namplivi holds.
LIBRARY_OWN = {"alloc", "compiler_builtins", "core", "panic_unwind", "std", "std_detect", "unwind"}
LIBRARY_NOT_LINKED = {
    "getopts", "panic_abort", "proc_macro", "profiler_builtins", "rustc_literal_escaper",
    "rustc_std_workspace_alloc", "rustc_std_workspace_core", "rustc_std_workspace_std", "sysroot",
    "test",
}

HEAD_REST = """
Namplivi itself is under the GNU Affero General Public License, version 3 or
later: the file LICENSE, beside this one.

This file is written by a tool from the components' own sources. Each licence
text is given once, under its number, followed by the components it covers,
each with the copyright notices of its own licence files. Then come the
components, each with its crates or its version, where it is built in, the
numbers of its licence texts and its notice files in full.

The components, each with its licence:

"""



class Refused(Exception):
    """What the tool cannot write a true file from."""


def components(source, system):
    """The list of the About box for `system`: each component's name, its licence, and its crates,
    None when it is not a crate."""
    start = re.search(r"pub const COMPONENTS: \[\(&str, &str, Origin, &\[Platform\]\); (\d+)\] = \[\n", source)
    if not start:
        raise Refused("the list COMPONENTS is not in about.rs as the tool reads it")
    body = source[start.end():source.index("\n];", start.end())]
    entry = re.compile(
        r'\(\s*"([^"]+)",\s*"([^"]+)",\s*(Crate|NotACrate|Crates\(&\[(.*?)\]\)),\s*(BOTH|WINDOWS|MAC),?\s*\)', re.S
    )
    found = []
    read = entry.findall(body)
    if len(read) != int(start.group(1)):
        raise Refused(f"the list COMPONENTS has {start.group(1)} entries, and {len(read)} were read")
    for name, licence, origin, crates, on in read:
        if on not in ("BOTH", SYSTEMS[system]["about"]):
            continue
        if origin == "Crate":
            found.append((name, licence, [name]))
        elif origin == "NotACrate":
            found.append((name, licence, None))
        else:
            found.append((name, licence, re.findall(r'"([^"]+)"', crates)))
    return found


def linked(tree):
    """The crates in the executable, each with its version, from `cargo tree --prefix depth
    --no-dedupe` on the normal dependencies of the target. A procedural macro runs in the compiler:
    it and what only it depends on are left out."""
    crates = {}
    under_a_macro = None
    for line in tree.splitlines():
        depth = re.match(r"\d+", line)
        package = line[depth.end():]
        depth = int(depth.group())
        if under_a_macro is not None and depth > under_a_macro:
            continue
        under_a_macro = None
        if "(proc-macro)" in package:
            under_a_macro = depth
            continue
        name, version = package.split(" ")[:2]
        crates[name] = version.lstrip("v")
    return crates


def compare(listed, crates):
    """Refuses a list whose crates are not those linked."""
    named = {crate for _, _, own in listed for crate in own or []}
    built = set(crates) - set(OURS)
    if named != built:
        raise Refused(
            f"linked and not in the About box: {sorted(built - named)}; "
            f"in the About box and not linked: {sorted(named - built)}"
        )


def read_text(path):
    """A licence file's text: UTF-8 or, failing that, Windows-1252; LF line endings, no trailing
    spaces, no page breaks, no empty lines around it."""
    with open(path, "rb") as f:
        data = f.read()
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError:
        text = data.decode("cp1252")
    return tidy(text)


def tidy(text):
    text = text.replace("\r\n", "\n").replace("\r", "\n").replace("\f", "")
    return "\n".join(line.rstrip() for line in text.split("\n")).strip("\n")


def licence_files(folder):
    if not os.path.isdir(folder):
        return []
    return sorted(
        name for name in os.listdir(folder)
        if name.upper().startswith(LICENCE_NAMES) and os.path.isfile(os.path.join(folder, name))
    )


def is_notice(name):
    """Whether a file, by its name, is a notice to give whole rather than a licence text."""
    return os.path.basename(name).upper().startswith(NOTICE_NAMES)


def texts_of_crate(name, version, folder, kept, climb):
    """The licence files of a crate, each with its text. `climb`: the crate was fetched by git, and
    its repository's root, above its folder, may hold them."""
    places = [folder]
    if climb:
        above = folder
        for _ in range(3):
            above = os.path.dirname(above)
            places.append(above)
    places.append(os.path.join(kept, f"{name}-{version}"))
    for place in places:
        names = licence_files(place)
        if names:
            return [(one, read_text(os.path.join(place, one))) for one in names]
    raise Refused(
        f"{name} {version} is packaged without a licence file: copy the one of its repository, "
        f"at that version, into scripts/licences/{name}-{version}/"
    )


# --- The licence texts, their notices and their comparison.

# A line that states a copyright or an author. "COPYRIGHT HOLDERS BE LIABLE" and "(c) You must
# retain" are terms of a licence, not notices: a notice has a year, a mark or a colon after the word.
MENTION = re.compile(
    r"[\s#*/;>-]*(?:portions\s+)?"
    r"(?:copyright\s*(?:\(c\)|©|\d|:)|copyright notices?:?$|\(c\)\s*\d|©\s*\d|authors?:)",
    re.I,
)
# The templates of a licence's appendix: "Copyright [yyyy] [name of copyright owner]" is its text.
PLACEHOLDER = re.compile(r"\byear\b|yyyy|<owner>|<copyright holders>", re.I)
END_OF_TERMS = ("end", "of", "terms", "and", "conditions")
# A first paragraph of at most this many words, not ending a sentence, is a title.
TITLE_WORDS = 16
# A paragraph of at most this many words holding an e-mail address signs the text.
SIGNATURE_WORDS = 12


def paragraphs(text):
    return [one for one in re.split(r"\n\s*\n", text) if one.strip()]


def words(text):
    """The words a comparison sees: no case, no punctuation, no mark of layout."""
    return tuple(re.findall(r"[a-z0-9]+", text.lower().replace("https://", "http://")))


def is_mention(line, following):
    if not MENTION.match(line) or PLACEHOLDER.search(line):
        return False
    # A sentence of the terms that starts with a copyright goes on on its next line.
    return not (following and following.lstrip()[:1].islower())


def split_notices(text):
    """A licence file's text without its copyright and author lines, and those lines."""
    kept, mentions = [], []
    for paragraph in paragraphs(text):
        lines = paragraph.split("\n")
        if "@" in paragraph and len(words(paragraph)) <= SIGNATURE_WORDS and len(lines) <= 3:
            mentions.extend(line.strip() for line in lines if line.strip())
            continue
        rest = []
        for at, line in enumerate(lines):
            following = lines[at + 1] if at + 1 < len(lines) else ""
            if is_mention(line, following):
                mentions.append(line.strip().lstrip("#*/;> ").strip())
            else:
                rest.append(line)
        if any(line.strip() for line in rest):
            kept.append("\n".join(rest).strip("\n"))
    return "\n\n".join(kept), [one for one in mentions if words(one)]


def compared(body):
    """Each line of a text with the words a comparison sees, None for what it sets aside: a title
    at the top, a line of marks, a template of a copyright notice, the end of the Apache terms. An
    empty line stands between two paragraphs."""
    out = []
    pieces = body.split("\n\n")
    for at, paragraph in enumerate(pieces):
        if at:
            out.append(("", None))
        seen = words(paragraph)
        aside = not seen or seen == END_OF_TERMS or (
            at == 0 and len(seen) <= TITLE_WORDS and len(pieces) > 1
            and not paragraph.rstrip().endswith((".", ":", ";", ","))
        )
        for line in paragraph.split("\n"):
            template = re.match(r"\W*copyright\b", line, re.I) and PLACEHOLDER.search(line)
            # A list's marks, numbers or bullets, are its layout.
            seen = words(re.sub(
                r"^[\W_]*(?:(?:\d{1,2}(?:\.\d{1,2})*\.|\(?[a-z0-9]{1,3}\))[\W_]*)?", "", line
            ))
            out.append((line, None if aside or template or not seen else seen))
    return out


def key(body):
    return tuple(word for _, seen in compared(body) if seen for word in seen)


def title(body):
    """What a text is called in its heading: its first line, without its marks of layout."""
    line = next(
        line for line in body.split("\n") if words(line) and not PLACEHOLDER.search(line)
    )
    line = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", line)
    line = line.strip(" #*=-_>/").strip()
    if len(line) > 60:
        line = line[:60].rsplit(" ", 1)[0] + "..."
    return line


def contained(outer, inner):
    """The runs of lines of `outer` that hold the text `inner` whole: (first, last) indexes in the
    lines of `compared(outer)`, the runs not overlapping. A run starts and ends with a line."""
    pieces = compared(outer)
    flat, starts, ends = [], set(), set()
    for at, (_, seen) in enumerate(pieces):
        if seen:
            starts.add(len(flat))
            flat.extend((word, at) for word in seen)
            ends.add(len(flat))
    wanted = key(inner)
    runs = []
    if not wanted:
        return runs
    at = 0
    while at + len(wanted) <= len(flat):
        if at in starts and at + len(wanted) in ends and \
                tuple(word for word, _ in flat[at:at + len(wanted)]) == wanted:
            runs.append((flat[at][1], flat[at + len(wanted) - 1][1]))
            at += len(wanted)
        else:
            at += 1
    return runs


def plain(markup, verbatim=False):
    text = html.unescape(re.sub(r"<[^>]+>", "", markup))
    lines = [line.rstrip() for line in text.split("\n")]
    if verbatim:
        return "\n".join(lines).strip("\n")
    text = "\n".join(line.strip() for line in lines if line.strip())
    return text.replace(HEADING, "\n").strip("\n")


# Stands where a heading starts, until the lines are laid out.
HEADING = "\x00"


def page_text(markup):
    """A piece of the copyright page as text: its lines one under the other, an empty line before
    each heading and around each notice, which keeps its own layout."""
    markup = re.sub(r"<h2>Table of Contents</h2>.*?(?=<h2)", "", markup, flags=re.S)
    markup = re.sub(r"<h[1-6][^>]*>", "\n" + HEADING, markup).replace("📦 ", "")
    pieces = []
    for at, piece in enumerate(re.split(r"<pre[^>]*>(.*?)</pre>", markup, flags=re.S)):
        text = plain(piece, verbatim=at % 2 == 1)
        if text:
            pieces.append(text)
    return "\n\n".join(pieces)


def library_parts(page):
    start = page.index("<h1")
    middle = re.search(r'<h2 id="out-of-tree-dependencies">', page).start()
    crates = re.split(r"(?=<h3>📦 )", page[middle:].split("</body>")[0])[1:]
    return page[start:middle], crates


def library_crate(title, crate):
    """A crate of the library's page: what the page says of it, then its licence files, each with
    the name the page gives it."""
    first = re.search(r"<details|<pre", crate)
    said = page_text(crate[:first.start()] if first else crate)
    said = "\n".join(line for line in said.split("\n") if line.strip() != "Notices:")
    files = []
    for at, (name, text) in enumerate(re.findall(
        r"(?:<summary><code>([^<]+)</code></summary>\s*)?<pre[^>]*>(.*?)</pre>", crate, flags=re.S
    )):
        files.append((f"{title}, {name or f'notice {at + 1}'}", tidy(plain(text, verbatim=True))))
    return said, files


def library_versions(lock):
    """The version of each crate of Rust's library, from the library's own `Cargo.lock`."""
    return dict(re.findall(r'(?m)^name = "([^"]+)"\nversion = "([^"]+)"$', lock))


def library_notices(page, rlibs, versions=None):
    """Of Rust's copyright page for the library: its part on the library's own files, then, for
    each crate built into the library for the target, under every version the page gives of it,
    what the page says of it and its licence files. A crate the page leaves out takes the files
    kept for it in `scripts/licences/<name>-<version>/`, at the version `versions` gives, the
    library's `Cargo.lock`. Returns the notices and the licence files."""
    own, crates = library_parts(page)
    notices = [("COPYRIGHT-library.html, the library's own files", page_text(own))]
    files = []
    for rlib in sorted(rlibs):
        if rlib in LIBRARY_OWN or rlib in LIBRARY_NOT_LINKED:
            continue
        names = {rlib, rlib.replace("_", "-")}
        found = False
        for crate in crates:
            title = re.match(r"<h3>📦 ([^<]+)</h3>", crate).group(1).strip()
            if any(re.match(re.escape(name) + r"-\d", title) for name in names):
                said, texts = library_crate(title, crate)
                notices.append((f"COPYRIGHT-library.html, {title}", said))
                files.extend(texts)
                found = True
        if not found:
            version = next((versions[name] for name in sorted(names) if name in (versions or {})), None)
            kept = os.path.join(KEPT, f"{rlib}-{version}") if version else None
            if not kept or not licence_files(kept):
                raise Refused(
                    f"Rust's library holds the crate {rlib}, and its copyright page has no notice for "
                    "it: say in scripts/licences.py whether it is the library's own or not linked, or "
                    "keep its licence files in scripts/licences/<name>-<version>/, at the version "
                    "the library's Cargo.lock names (`rustup component add rust-src` installs it)"
                )
            title = f"{rlib}-{version}"
            notices.append((f"Rust's library, {title}",
                            f"Built into Rust's library, which its copyright page does not say; "
                            f"the licence files of {title}."))
            files.extend((f"{title}, {one}", read_text(os.path.join(kept, one))) for one in licence_files(kept))
    return notices, files


def library_licences(page):
    """The licences the page names for the library's own files."""
    own, _ = library_parts(page)
    names = set()
    for expression in re.findall(r"<b>License:</b>([^<]+)", own):
        names.update(
            word for word in re.findall(r"[A-Za-z0-9.+-]+", expression)
            if word not in ("OR", "AND", "WITH")
        )
    return sorted(names)


# --- The file.

def check_text(owner, name, text):
    if not text.strip():
        raise Refused(f"{owner}: {name} is empty")
    if any(line.startswith(HEADINGS) for line in text.split("\n")):
        raise Refused(f"{owner}: {name} holds a line that reads as a heading of the file")


def texts(sections):
    """The distinct licence texts, in the order the components first give them: each with its
    body, as its first file gives it without its notices, and what it covers: the component, the
    file and the file's notices."""
    found = {}
    for section in sections:
        if not section["files"]:
            raise Refused(f"{section['name']} has no licence text")
        for name, text in section["files"]:
            check_text(section["name"], name, text)
            body, mentions = split_notices(text)
            seen = key(body)
            if not seen:
                raise Refused(f"{section['name']}: {name} holds no licence text but its notices")
            found.setdefault(seen, {"body": body, "covers": []})["covers"].append(
                (section["name"], name, mentions)
            )
    return list(found.values())


def laid_out(found):
    """The texts in the order they are given, each referring only to texts above it, and each
    text's paragraphs with the runs that hold another text whole replaced by a reference."""
    by_size = sorted(range(len(found)), key=lambda at: -len(key(found[at]["body"])))
    parts = {}
    for at, text in enumerate(found):
        pieces = [paragraph for paragraph, _ in compared(text["body"])]
        refers = [None] * len(pieces)
        taken = set()
        for other in by_size:
            if other == at:
                continue
            for first, last in contained(text["body"], found[other]["body"]):
                span = set(range(first, last + 1))
                if span & taken:
                    continue
                taken |= span
                refers[first] = other
                for one in range(first + 1, last + 1):
                    refers[one] = "gone"
        parts[at] = (pieces, refers)
    order = []

    def place(at):
        if at in order:
            return
        for refer in parts[at][1]:
            if isinstance(refer, int):
                place(refer)
        order.append(at)

    for at in range(len(found)):
        place(at)
    return order, parts


def name_repeated_runs(body, number=None, given=None):
    """A text whose run of paragraphs repeats, word for word, a run given above in the same text:
    the repeat is named instead of given again. A run counts when it is longer than
    `REPEAT_MIN_CHARS`. Then a long paragraph another text above already gave, which `given` holds
    by its words, is named; this text's own long paragraphs join `given` under its `number`."""
    body = name_runs_within(body)
    if given is None:
        return body
    out = []
    for piece in body.split("\n\n"):
        seen = " ".join(piece.split())
        if len(seen) > REPEAT_MIN_CHARS and not seen.startswith("[Here "):
            if seen in given and given[seen] != number:
                first = " ".join(seen.split()[:6])
                piece = (f"[Here, word for word, the paragraph of the text {given[seen]} that begins "
                         f"\"{first}...\".]")
            else:
                given.setdefault(seen, number)
        out.append(piece)
    return "\n\n".join(out)


def name_runs_within(body):
    pieces = body.split("\n\n")
    seen = [" ".join(piece.split()) for piece in pieces]
    out = []
    at = 0
    while at < len(pieces):
        best = (0, 0)
        for earlier in range(at):
            length = 0
            while at + length < len(pieces) and earlier + length < at and \
                    seen[earlier + length] == seen[at + length]:
                length += 1
            size = sum(len(one) for one in seen[at:at + length])
            if size > REPEAT_MIN_CHARS and length > best[0]:
                best = (length, earlier)
        if best[0]:
            first = " ".join(seen[at].split()[:6])
            out.append(f"[Here again, word for word, the {best[0]} paragraphs given above in this "
                       f"text from \"{first}...\".]" if best[0] > 1 else
                       f"[Here again, word for word, the paragraph given above in this text that "
                       f"begins \"{first}...\".]")
            at += best[0]
        else:
            out.append(pieces[at])
            at += 1
    return "\n\n".join(out)


# Characters a repeated run must exceed to be named rather than given again.
REPEAT_MIN_CHARS = 200


def render(sections, system="windows"):
    """The file's text for `system`. A section: name, licence, crates (name and version), notes,
    files and notices (name and text)."""
    out = [SYSTEMS[system]["head"] + HEAD_REST]
    for section in sections:
        out.append(f"{section['name']}: {section['licence']}\n")
    found = texts(sections)
    order, parts = laid_out(found)
    number = {at: place + 1 for place, at in enumerate(order)}
    titles = {}
    numbers_of = {section["name"]: [] for section in sections}
    long_paragraphs = {}
    for at in order:
        pieces, refers = parts[at]
        body = []
        for piece, refer in zip(pieces, refers):
            if refer is None:
                body.append(piece)
            elif refer != "gone":
                body.extend(["", f"[Here stands the text {number[refer]}, {titles[refer]}, given in full above.]", ""])
        body = name_repeated_runs(
            re.sub(r"\n{3,}", "\n\n", "\n".join(body)).strip("\n"), number[at], long_paragraphs
        )
        titles[at] = title(found[at]["body"])
        out.append(f"\n\n{TEXT}{number[at]}: {titles[at]} ===\n{body}\n\nCovers:\n")
        for owner, name, mentions in found[at]["covers"]:
            if number[at] not in numbers_of[owner]:
                numbers_of[owner].append(number[at])
            out.append(f"\n{COVERS}{owner}, {name} ---\n")
            out.append("".join(line + "\n" for line in mentions) or "No copyright notice in this file.\n")
    given = {}
    for section in sections:
        out.append(f"\n\n{COMPONENT}{section['name']} ===\nLicence: {section['licence']}\n")
        for crate, version in section["crates"]:
            out.append(f"Crate: {crate} {version}\n")
        for note in section["notes"]:
            out.append(note + "\n")
        numbers = ", ".join(str(one) for one in sorted(numbers_of[section["name"]]))
        out.append(f"Licence texts: {numbers}\n")
        for name, text in section.get("notices", []):
            check_text(section["name"], name, text)
            seen = " ".join(text.split())
            if seen in given:
                text = f"[The same as the notice {given[seen][1]} of {given[seen][0]}, given above.]"
            else:
                given[seen] = (section["name"], name)
            out.append(f"\n{NOTICE}{name} ---\n{text}\n")
    return "".join(out)


def run(*command):
    result = subprocess.run(command, cwd=ROOT, capture_output=True, timeout=CEILING)
    if result.returncode != 0:
        raise Refused(f"{' '.join(command[:2])}: {result.stderr.decode('utf-8', 'replace').strip()}")
    return result.stdout.decode("utf-8")


def wx_root(environ=os.environ, config=CARGO_CONFIG):
    """The wxWidgets sources: the folder `WXWIDGETS_DIR` names, set, or else read in the Cargo
    configuration, as Cargo itself takes it."""
    folder = environ.get("WXWIDGETS_DIR")
    named = "WXWIDGETS_DIR"
    if not folder:
        named = ".cargo/config.toml"
        try:
            with open(config, "rb") as f:
                value = tomllib.load(f).get("env", {}).get("WXWIDGETS_DIR")
        except (OSError, tomllib.TOMLDecodeError):
            value = None
        if isinstance(value, dict):
            path = str(value.get("value", ""))
            # Cargo takes a relative path from the folder that holds `.cargo`.
            base = os.path.dirname(os.path.dirname(os.path.abspath(config)))
            folder = os.path.join(base, path) if value.get("relative") and path else path
        elif isinstance(value, str):
            folder = value
    if not folder or not os.path.isdir(folder):
        raise Refused(f"the wxWidgets folder {named} names is not there")
    return folder


def files_under(root, relatives, name):
    files = []
    for relative in relatives:
        path = os.path.join(root, *relative.split("/"))
        if not os.path.isfile(path):
            raise Refused(f"{name}: {relative} is not in its sources")
        files.append((relative, read_text(path)))
    return files


def licences_then_notices(files):
    """Licence texts, then notices."""
    return [one for one in files if not is_notice(one[0])], [one for one in files if is_notice(one[0])]


def rust_library(target):
    """The notes, the licence texts and the notices of Rust's standard library for `target`, from
    the installed toolchain."""
    sysroot = run("rustc", "--print", "sysroot").strip()
    version = run("rustc", "--version").split(" ")[1]
    documents = os.path.join(sysroot, "share", "doc", "rust")
    page = os.path.join(documents, "COPYRIGHT-library.html")
    libraries = os.path.join(sysroot, "lib", "rustlib", target, "lib")
    if not os.path.isfile(page) or not os.path.isdir(libraries):
        raise Refused(f"the Rust toolchain lacks its copyright page or its libraries for {target}")
    rlibs = {
        re.sub(r"^lib(.+)-[0-9a-f]+\.rlib$", r"\1", name)
        for name in os.listdir(libraries) if name.endswith(".rlib")
    }
    with open(page, encoding="utf-8") as f:
        page = f.read()
    # The versions of the library's crates, which the rust-src component carries.
    lock = os.path.join(sysroot, "lib", "rustlib", "src", "rust", "library", "Cargo.lock")
    versions = {}
    if os.path.isfile(lock):
        with open(lock, encoding="utf-8") as f:
            versions = library_versions(f.read())
    notices, files = library_notices(page, rlibs, versions)
    relatives = [f"licenses/{name}.txt" for name in library_licences(page)]
    files += files_under(documents, relatives, "Rust standard library")
    return [f"Version {version}."], files, notices


def crate_section(name, licence, crates, versions, packages):
    files = {}
    notes = []
    for crate in crates:
        package = packages[(crate, versions[crate])]
        folder = os.path.dirname(package["manifest_path"])
        by_git = (package.get("source") or "").startswith("git+")
        for file, text in texts_of_crate(crate, versions[crate], folder, KEPT, by_git):
            files.setdefault(file, []).append((crate, text))
        source = package.get("repository")
        if source and f"Source: {source}" not in notes:
            notes.append(f"Source: {source}")
    blocks = []
    for file in sorted(files):
        texts = files[file]
        if len({text for _, text in texts}) == 1:
            # The crates of one line share the file: it is given once.
            blocks.append((file, texts[0][1]))
        else:
            blocks.extend((f"{crate}/{file}", text) for crate, text in texts)
    licences, notices = licences_then_notices(blocks)
    return {
        "name": name, "licence": licence, "notes": notes, "files": licences, "notices": notices,
        "crates": [(crate, versions[crate]) for crate in crates],
    }


# --- The engine and the plugin.

def first_comment(text, first_block=False):
    """The comments a source file starts with, without their marks: its notice. Code ends it, and
    with `first_block` the end of the first block comment, which a description may follow."""
    lines, block = [], False
    for line in text.split("\n"):
        stripped = line.strip()
        if block:
            end = stripped.find("*/")
            lines.append(stripped[:end] if end >= 0 else line)
            block = end < 0
            if not block and first_block:
                break
        elif stripped.startswith("//"):
            lines.append(re.sub(r"^ ", "", stripped[2:]))
        elif stripped.startswith("/*"):
            rest = stripped[2:]
            end = rest.find("*/")
            lines.append(rest[:end] if end >= 0 else rest)
            block = end < 0
        elif stripped:
            break
        else:
            lines.append("")
    # A line of marks only, `//***` or `// ----`, is layout.
    lines = ["" if re.fullmatch(r"[\s*/=_-]*", one) else re.sub(r"^ ?\* ?", "", one.rstrip()) for one in lines]
    return tidy(textwrap.dedent("\n".join(lines)))


def has_notice(text):
    return any(MENTION.match(line) for line in first_comment(text).split("\n"))


def pins():
    """The versions `scripts/fetch_deps.sh` fetches into `third_party/`."""
    with open(FETCH_DEPS, encoding="utf-8") as f:
        script = f.read()
    found = {}
    for name in ("EIGEN_VER", "JUCE_VER", "NAM_VER", "ADT_COMMIT"):
        value = re.search(rf"^{name}=(\S+)$", script, re.M)
        if not value:
            raise Refused(f"scripts/fetch_deps.sh no longer sets {name}")
        found[name] = value.group(1)
    return found


def check_pins(tp, pinned):
    """Refuses a `third_party/` that does not hold the versions pinned."""
    marks = [
        os.path.join(tp, "eigen", f".version-{pinned['EIGEN_VER']}"),
        os.path.join(tp, f"NeuralAmpModelerCore-{pinned['NAM_VER']}", f".version-v{pinned['NAM_VER']}"),
        os.path.join(tp, "AudioDSPTools", f".commit-{pinned['ADT_COMMIT']}"),
    ]
    for mark in marks:
        if not os.path.isfile(mark):
            raise Refused(f"third_party/ lacks {os.path.relpath(mark, tp)}: run scripts/fetch_deps.sh")
    juce = os.path.join(tp, "JUCE", "CMakeLists.txt")
    with open(juce, encoding="utf-8") as f:
        if f"project(JUCE VERSION {pinned['JUCE_VER']}" not in f.read():
            raise Refused(f"third_party/JUCE is not JUCE {pinned['JUCE_VER']}: run scripts/fetch_deps.sh")


def main_checkout():
    listed = run("git", "worktree", "list", "--porcelain")
    return listed.split("\n", 1)[0].removeprefix("worktree ").strip()


def checkout_with(relative):
    """This checkout when it holds `relative`, else the main checkout."""
    for place in (ROOT, main_checkout()):
        if os.path.exists(os.path.join(place, relative)):
            return place
    raise Refused(f"neither this checkout nor the main checkout holds {relative}")


def ninja_deps(data):
    """Ninja's dependency log: each output with the files the compiler read for it, the last
    record of an output standing."""
    if not data.startswith(b"# ninjadeps\n"):
        raise Refused("the engine's build has no dependency log Ninja wrote")
    version, = struct.unpack_from("<i", data, 12)
    if version != 4:
        raise Refused(f"the engine's dependency log is of version {version}, the tool reads 4")
    at, paths, deps = 16, [], {}
    while at + 4 <= len(data):
        size, = struct.unpack_from("<I", data, at)
        at += 4
        record = data[at:at + (size & 0x7FFFFFFF)]
        at += size & 0x7FFFFFFF
        if size & 0x80000000:
            output, = struct.unpack_from("<i", record, 0)
            deps[output] = struct.unpack_from(f"<{(len(record) - 12) // 4}i", record, 12)
        else:
            paths.append(record[:-4].rstrip(b"\0").decode("utf-8"))
    return {
        paths[output].replace("\\", "/"): [paths[one] for one in inputs] for output, inputs in deps.items()
    }


def current_objects(build_ninja, suffix=".obj"):
    """The objects the build makes today, their names ending in `suffix`, and the CMake target of
    each."""
    objects = {}
    for line in build_ninja.split("\n"):
        found = re.match(rf"build (CMakeFiles[\\/]([^\\/]+)\.dir[^:]*?{re.escape(suffix)}):", line)
        if found:
            objects[found.group(1).replace("\\", "/")] = found.group(2)
    return objects


def juce_vendored(tp):
    """Where JUCE's bill of materials says each library is vendored, under `modules/`, and the
    library's name and version, with JUCE's own version."""
    with open(os.path.join(tp, "JUCE", "JUCE.spdx.json"), encoding="utf-8") as f:
        bill = json.load(f)
    places, version = {}, None
    for package in bill["packages"]:
        if package["name"] == "JUCE":
            version = package["versionInfo"]
        found = re.match(r"Vendored at (\S+) in", package.get("sourceInfo", ""))
        if found:
            places[found.group(1)] = (package["name"], package["versionInfo"])
    return places, version


def component_of(path, checkout, vendored):
    """The component a file the compiler read belongs to, None for Namplivi's own and the
    toolchain's."""
    path = path.replace("\\", "/")
    prefix = checkout.replace("\\", "/").rstrip("/") + "/"
    if not path.lower().startswith(prefix.lower()):
        return None
    relative = path[len(prefix):]
    if relative.startswith("third_party/"):
        inner = relative[len("third_party/"):]
        top = inner.split("/")[0]
        if top == "JUCE":
            inside = inner[len("JUCE/"):]
            places = [place for place in vendored if inside.startswith(place + "/")]
            if places:
                name = vendored[max(places, key=len)][0]
                return JUCE_NAMES.get(name, name)
            return "JUCE"
        if top.startswith("NeuralAmpModelerCore-"):
            if inner.split("/")[1:3] == ["Dependencies", "nlohmann"]:
                return "JSON for Modern C++"
            return "NAM Core"
        return {"eigen": "Eigen", "AudioDSPTools": "AudioDSPTools"}.get(top, f"third_party/{top}")
    if relative.startswith(("engine/", "plugin/")):
        if relative in BORROWED:
            return BORROWED[relative]
        with open(os.path.join(checkout, *relative.split("/")), encoding="utf-8", errors="replace") as f:
            if has_notice(f.read()):
                return f"{relative}, which carries another's notice"
    return None


def compiled(checkout, vendored, system="windows"):
    """Each component the engine's build compiles into what is shipped, with where: the engine,
    the plugin or both."""
    shipped = SYSTEMS[system]["shipped"]
    build = os.path.join(checkout, BUILD)
    with open(os.path.join(build, ".ninja_deps"), "rb") as f:
        deps = ninja_deps(f.read())
    with open(os.path.join(build, "build.ninja"), encoding="utf-8") as f:
        objects = current_objects(f.read(), SYSTEMS[system]["object"])
    parts = {}
    for output, target in objects.items():
        if target not in shipped:
            continue
        if output not in deps:
            raise Refused(f"the engine's build has not compiled {output}: build it again")
        for path in deps[output]:
            name = component_of(path, checkout, vendored)
            if name:
                parts.setdefault(name, set()).add(shipped[target])
    return parts


def compare_native(listed, built):
    """Refuses a list whose C++ components are not those the engine's build compiles."""
    named = {name for name, _, crates in listed if crates is None and NOT_CRATES.get(name, {}).get("native")}
    if named != set(built):
        raise Refused(
            f"compiled into the engine or the plugin and not in the About window: "
            f"{sorted(set(built) - named)}; in the About window and not compiled: {sorted(named - set(built))}"
        )


def native_version(name, pinned, vendored, juce):
    if name == "JUCE":
        return juce
    for library, version in vendored.values():
        if JUCE_NAMES.get(library, library) == name:
            return version
    return {
        "NAM Core": pinned["NAM_VER"], "Eigen": pinned["EIGEN_VER"],
        "AudioDSPTools": f"commit {pinned['ADT_COMMIT']}",
    }.get(name)


def not_a_crate(name, system):
    """What `NOT_CRATES` says of a component on `system`: its entry, with what differs there."""
    entry = dict(NOT_CRATES[name])
    entry.update(entry.pop("macos", {}) if system == "macos" else {})
    entry.pop("macos", None)
    return entry


def sources_of(name, roots, nam, system="windows"):
    """The licence texts and the notices of a component that is not a crate."""
    files = []
    for kind, relative in not_a_crate(name, system)["sources"]:
        relative = relative.replace("{nam}", nam)
        root = roots[kind.split("-")[0]]
        path = os.path.join(root, *relative.split("/"))
        if not os.path.isfile(path):
            raise Refused(f"{name}: {relative} is not in its sources")
        shown = os.path.basename(relative) if kind.startswith(("tp", "repo")) else relative
        if kind.endswith(("-header", "-header1", "-header-notice")):
            with open(path, encoding="utf-8", errors="replace") as f:
                text = first_comment(f.read(), kind.endswith("-header1"))
            files.append((f"{shown}, its first comment", text, kind.endswith("-notice")))
        elif kind == "repo" and relative == "LICENSE":
            files.append(("LICENSE, the GNU AGPL 3.0", read_text(path), False))
        else:
            files.append((shown, read_text(path), kind.endswith("-notice") or is_notice(shown)))
    return [(n, t) for n, t, notice in files if not notice], [(n, t) for n, t, notice in files if notice]


def gather_sections(system=None):
    """What `render` lays out for `system`, this machine's by default, from this machine's
    sources."""
    system = system or host_system()
    with open(ABOUT, encoding="utf-8") as f:
        listed = components(f.read(), system)
    versions = linked(run(
        "cargo", "tree", "--package", "namplivi", "--target", SYSTEMS[system]["target"], "--edges", "normal",
        "--offline", "--locked", "--prefix", "depth", "--no-dedupe", "--format", "{p}",
    ))
    compare(listed, versions)
    pinned = pins()
    tp_checkout = checkout_with("third_party")
    tp = os.path.join(tp_checkout, "third_party")
    check_pins(tp, pinned)
    vendored, juce = juce_vendored(tp)
    built = compiled(checkout_with(os.path.join(BUILD, ".ninja_deps")), vendored, system)
    compare_native(listed, built)
    metadata = json.loads(run("cargo", "metadata", "--format-version", "1", "--offline", "--locked"))
    packages = {(package["name"], package["version"]): package for package in metadata["packages"]}
    roots = {"wx": wx_root(), "tp": tp, "repo": ROOT, "kept": KEPT}
    roots["prism"] = os.path.join(
        os.path.dirname(packages[("prism-sys", versions["prism-sys"])]["manifest_path"]), "prism"
    )
    nam = f"NeuralAmpModelerCore-{pinned['NAM_VER']}"
    sections = []
    for name, licence, crates in listed:
        if crates is not None:
            sections.append(crate_section(name, licence, crates, versions, packages))
            continue
        if name not in NOT_CRATES:
            raise Refused(f"{name} is not a crate, and scripts/licences.py does not know where its texts are")
        entry = not_a_crate(name, system)
        notes = list(entry.get("notes", []))
        if entry["sources"][0][0] == "rust":
            notes, files, notices = rust_library(SYSTEMS[system]["target"])
        else:
            files, notices = sources_of(name, roots, nam, system)
        if entry.get("native"):
            version = native_version(name, pinned, vendored, juce)
            if version:
                inside = " in JUCE" if any(kind == "wx" for kind, _ in entry["sources"]) else ""
                notes.insert(0, f"Version {version}{inside}.")
            notes.append(SYSTEMS[system]["where"][tuple(sorted(built[name]))])
        sections.append({
            "name": name, "licence": licence, "crates": [], "notes": notes, "files": files,
            "notices": notices,
        })
    return sections


def gather(system=None):
    system = system or host_system()
    return render(gather_sections(system), system)


def main(argv):
    output = SYSTEMS[host_system()]["output"]
    if "--output" in argv:
        at = argv.index("--output")
        if at + 1 >= len(argv):
            print(__doc__, file=sys.stderr)
            return 2
        output = argv[at + 1]
        argv = argv[:at] + argv[at + 2:]
    command = argv[0] if argv else "write"
    if command not in ("write", "check"):
        print(__doc__, file=sys.stderr)
        return 2
    try:
        text = gather().encode("utf-8")
    except Refused as refused:
        print(f"licences: {refused}", file=sys.stderr)
        return 1
    if command == "check":
        current = b""
        if os.path.isfile(output):
            with open(output, "rb") as f:
                current = f.read()
        if current != text:
            print(
                f"licences: {os.path.basename(output)} is not what the sources give today: "
                "run python -I -X utf8 scripts/licences.py",
                file=sys.stderr,
            )
            return 1
        return 0
    with open(output, "wb") as f:
        f.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
