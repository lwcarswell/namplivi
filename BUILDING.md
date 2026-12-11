# Building Namplivi

Namplivi builds on 64-bit Windows and on macOS on Apple Silicon: the section macOS below covers the
Mac. On Windows, the engine is built for AVX2 processors: it and its tests run only on such a
processor.

## Prerequisites

- Visual Studio 2022, or its Build Tools, with the x64 C++ tools, a Windows SDK and the ATL
  component (`Microsoft.VisualStudio.Component.VC.ATL`), which Prism requires.
- LLVM in its default installation folder, or the Visual Studio Clang C++ tools. `clang-cl`
  builds the engine; `libclang.dll` is used to build wxDragon. If `libclang.dll` is not found,
  set the `LIBCLANG_PATH` variable to its folder.
- CMake on the PATH. CMake 3.31 does not build Prism; released versions are built with
  CMake 4.4.2.
- Ninja on the PATH, for the engine.
- rustup.
- Python 3, which the engine build runs.
- GNU gettext, with `msgfmt` on the PATH to build the application and `xgettext` for its tests.
- Git for Windows, with Git Bash.
- Network access for the first build, which downloads the crates, the wxWidgets sources and the
  engine libraries.

## Build

Run these commands at the root of the clone, in this order. Run `fetch_deps.sh` in Git Bash, the
others in a command prompt or in PowerShell.

```
rustup toolchain install
bash scripts/fetch_deps.sh
scripts\build_prism.cmd
scripts\build_engine.cmd
cargo build
```

`rustup toolchain install` installs the Rust version that `rust-toolchain.toml` names.

`scripts/fetch_deps.sh` downloads Eigen, JUCE, NAM Core and AudioDSPTools into `third_party\`.

`scripts\build_prism.cmd` builds Prism, the library that talks to the screen reader, into
`build\prism\0.1.7\`.

`scripts\build_engine.cmd` builds the engine, `NampliviEngine.dll`, the VST3 plugin,
`Namplivi.vst3`, and their test programs into `build\cmake\Release\`.

`cargo build` builds the application into `target\debug\namplivi.exe`. The first time, it
downloads and builds wxWidgets into `build\wx\0.9.25\debug\`.

## macOS

Namplivi builds on macOS 11 or later, on Apple Silicon: the engine, the plugin as VST3 and Audio
Unit, the application and their tests.

Prerequisites: Xcode or its Command Line Tools (`xcode-select --install`), and from Homebrew
`cmake`, `ninja`, `gettext` and `rustup`. Then, at the root of the clone:

```
rustup toolchain install
bash scripts/fetch_deps.sh
bash scripts/build_prism.sh
bash scripts/build_engine.sh
cargo build
bash scripts/bundle_macos.sh
open target/debug/Namplivi.app
```

`scripts/build_prism.sh` builds Prism into `build/prism/0.1.7/`; Prism speaks through VoiceOver.

`scripts/build_engine.sh` builds the engine, `libNampliviEngine.dylib`, the plugin as
`Namplivi.vst3` and `Namplivi.component`, and their test programs into `build/cmake/Release/`.

`scripts/bundle_macos.sh` assembles `target/debug/Namplivi.app`, with the engine inside it, signed
ad hoc: enough to run on the Mac that built it. The first time the application opens an input
device, macOS asks for access to the microphone.

To try the plugin, `bash scripts/install_plugin_dev.sh target/debug/Namplivi.app` copies the VST3
and the Audio Unit into `~/Library/Audio/Plug-Ins/VST3/` and `~/Library/Audio/Plug-Ins/Components/`,
and records that application as the one the plugin starts.

`bash scripts/build_release_macos.sh` builds the release products into `build/release/`, and
`bash scripts/sign_macos.sh build/release <output folder>` signs them and packs them into
`Namplivi.dmg`, whose application carries the two plugins. Without a Developer ID, the script signs ad hoc and
notarises nothing: the products then open only on the Mac that made them.

The tests run as on Windows, with `/` in the paths: `ctest --test-dir build/cmake/Release
--output-on-failure`, `build/cmake/Release/plugin_tests` and `cargo test`.

## Run the application

The application loads `NampliviEngine.dll` from the path that the `NAMPLIVI_ENGINE_DLL` variable
names, or, without it, from its executable's folder. `cargo build` does not copy the engine
next to `target\debug\namplivi.exe`: set the variable to the full path of the built engine. In
PowerShell, at the root of the clone:

```
$env:NAMPLIVI_ENGINE_DLL = "$PWD\build\cmake\Release\NampliviEngine.dll"
cargo run -p namplivi
```

## Tests

### Rust tests

`cargo test` runs the unit tests of the core and of the application.

The tests that need the engine load `build\cmake\Release\NampliviEngine.dll` from this clone, or
the file that `NAMPLIVI_ENGINE_DLL` names. Those that talk to the plugin also start
`plugin_tests.exe`, taken from the engine folder. Without these files, these tests print
`skipped:` followed by the reason, and pass without checking anything. The tests that need an
ASIO driver do the same on a machine that has none. Cargo shows these messages only with
`cargo test -- --nocapture`.

### Engine tests

```
ctest --test-dir build/cmake/Release --output-on-failure
```

Ctest runs seven programs: `engine_tests` and the six test benches `compressor_tests`,
`delay_tests`, `ir_tests`, `reverb_tests`, `tone_tests` and `parameter_concurrency_tests`. With no
ASIO driver installed, the `engine_tests` tests that need one write `SKIP` and are skipped.

### Plugin tests

```
build\cmake\Release\plugin_tests.exe
```

Ctest does not run these tests. The one that runs the plugin through pluginval is skipped, with a
`SKIP` message, if pluginval is not on the PATH, not in `C:\Program Files\pluginval\`, and not
named by the `PLUGINVAL` variable.

### Formatting and lint

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Try the plugin

In a command prompt run as administrator, at the root of the clone:

```
scripts\install_plugin_dev.cmd <full path of target\debug\namplivi.exe>
```

The script copies `Namplivi.vst3` from `build\release\`, or from `build\cmake\Release\` when the
release was not assembled, to `%CommonProgramFiles%\VST3\`, and `NampliviEngine.dll` from the same
folder next to the application. If a host still has the plugin loaded, or if the application is
running, the copy fails: the script says so and stops with an error code. Without a path, the
script only prints its usage; a path that is not an existing file is refused. Neither changes
anything.

It then writes the path of the application to the `ApplicationPath` value of
`HKCU\Software\Namplivi`. When no Namplivi application answers it, the plugin starts that one.
