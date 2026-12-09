// The plugin's test hooks. The shared code the VST3 and plugin_tests both link is compiled once,
// without NAMPLIVI_TEST_HOOKS: this file goes into the embedded engine's two copies instead, of which
// only plugin_tests' has the hooks.
#include "processor.h"

namespace npl {
#if defined(NAMPLIVI_TEST_HOOKS) && NAMPLIVI_TEST_HOOKS
namespace {
std::mutex lock;
std::string imposed;
}

void Processor::setLanguageForTests(const std::string& language) { std::lock_guard guard(lock);imposed=language; }
std::string Processor::languageForTests() { std::lock_guard guard(lock);return imposed; }
#else
std::string Processor::languageForTests() { return {}; }
#endif
}
