#pragma once
// The state package the application's core makes (crates/namplivi-core/src/state_package.rs, which
// describes the layout). Both sides change together, under a new format number.
#include <juce_core/juce_core.h>
#include <json.hpp>
#include <cstdint>
#include <stdexcept>
#include <string>
#include <vector>

namespace npl {

inline constexpr uint32_t StateFormat=1;
inline constexpr uint64_t MaximumBodyBytes=512ull*1024*1024;
inline constexpr uint32_t MaximumManifestBytes=16u*1024*1024;

// The reason a package is refused, in words the plugin's window shows.
struct PackageError : std::runtime_error { using std::runtime_error::runtime_error; };

struct StateFile { std::string sha256; std::string bytes; };

// How the instance takes a stereo input; a mono input is taken as it is. The manifest names them
// "average", "left", "right" and "dualMono".
enum class InputMode { Average, Left, Right, DualMono };

struct State {
    std::string instance,name;
    InputMode inputMode=InputMode::Average;
    nlohmann::json plan;
    std::vector<StateFile> files;
};

// Reads and validates the whole package: header, body, manifest, each file against its
// fingerprint, each file of the plan present. Throws PackageError.
State readState(const void* data,size_t size);

// Writes each file of `state` into `cache`, named by its fingerprint, unless a file of that name
// and content is already there, and returns the plan with its paths pointing at those files.
// Throws PackageError.
nlohmann::json planInCache(const State& state,const juce::File& cache);

}
