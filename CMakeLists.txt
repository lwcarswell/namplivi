cmake_minimum_required(VERSION 3.22)
project(Namplivi VERSION 0.1 LANGUAGES C CXX)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_MSVC_RUNTIME_LIBRARY MultiThreadedDLL)
set(ROOT "${CMAKE_CURRENT_SOURCE_DIR}")
set(ENGINE "${ROOT}/engine")
set(TEXT "${ENGINE}/text")
set(PLUGIN "${ROOT}/plugin")
set(ENGINE_TESTS "${ENGINE}/tests")
set(CORE "${ROOT}/third_party/NeuralAmpModelerCore-0.6.1")
# What differs between the platforms. Windows: clang-cl's options, the engine built for AVX2, ASIO
# and WASAPI, the plugin as VST3. macOS: clang's, Core Audio, the plugin as VST3 and Audio Unit.
if(MSVC)
  set(NAMPLIVI_CXX_OPTIONS /utf-8 /Zc:__cplusplus /arch:AVX2 /EHsc)
  set(NAMPLIVI_FORCE_INCLUDE /FI)
  set(NAMPLIVI_PRECISE_FP /fp:precise)
  set(NAMPLIVI_KEEP_ASSERTS /UNDEBUG)
  set(NAMPLIVI_DEVICE_SOURCES ${ENGINE}/asio_device.cpp ${ENGINE}/wasapi_output.cpp)
  set(NAMPLIVI_DEVICE_DEFINITIONS NAMPLIVI_ASIO=1)
  set(NAMPLIVI_PLUGIN_FORMATS VST3)
  set(NAMPLIVI_PLUGIN_OPTIONS)
elseif(APPLE)
  set(NAMPLIVI_CXX_OPTIONS -finput-charset=UTF-8)
  set(NAMPLIVI_FORCE_INCLUDE -include)
  # No fused multiply-add where the effects are compared sample by sample with their references.
  set(NAMPLIVI_PRECISE_FP -ffp-contract=off)
  set(NAMPLIVI_KEEP_ASSERTS -UNDEBUG)
  set(NAMPLIVI_DEVICE_SOURCES ${ENGINE}/asio_device.cpp ${ENGINE}/separate_output_none.cpp)
  set(NAMPLIVI_DEVICE_DEFINITIONS NAMPLIVI_COREAUDIO=1)
  set(NAMPLIVI_PLUGIN_FORMATS VST3 AU)
  set(NAMPLIVI_PLUGIN_OPTIONS BUNDLE_ID com.namplivi.plugin)
else()
  message(FATAL_ERROR "Namplivi builds on Windows and macOS.")
endif()
add_subdirectory("${ROOT}/third_party/JUCE" JUCE EXCLUDE_FROM_ALL)
set(NAM_SRC ${CORE}/NAM/activations.cpp ${CORE}/NAM/container.cpp ${CORE}/NAM/conv1d.cpp
  ${CORE}/NAM/convnet.cpp ${CORE}/NAM/dsp.cpp ${CORE}/NAM/get_dsp.cpp ${CORE}/NAM/linear.cpp
  ${CORE}/NAM/lstm.cpp ${CORE}/NAM/nam_file.cpp ${CORE}/NAM/ring_buffer.cpp ${CORE}/NAM/sequential.cpp
  ${CORE}/NAM/util.cpp ${CORE}/NAM/wav.cpp
  ${CORE}/NAM/wavenet/a2_fast.cpp ${CORE}/NAM/wavenet/model.cpp ${CORE}/NAM/wavenet/slimmable.cpp)
# Gives `target` engine/text: `tr()` and its translations of the texts the listed sources give it,
# read from the application's catalogues at build time (scripts/cpp_catalogue.py).
find_package(Python3 COMPONENTS Interpreter REQUIRED)
function(namplivi_catalogue target)
  set(NAMPLIVI_CATALOGUE_DIR "${CMAKE_CURRENT_BINARY_DIR}/catalogue/${target}")
  file(GLOB NAMPLIVI_CATALOGUES CONFIGURE_DEPENDS "${ROOT}/crates/namplivi-core/po/*.po")
  add_custom_command(OUTPUT "${NAMPLIVI_CATALOGUE_DIR}/namplivi_catalogue.inc"
    COMMAND Python3::Interpreter -I -X utf8 "${ROOT}/scripts/cpp_catalogue.py" "${ROOT}/crates/namplivi-core/po"
      "${NAMPLIVI_CATALOGUE_DIR}/namplivi_catalogue.inc" "${TEXT}/text.cpp" ${ARGN}
    DEPENDS "${ROOT}/scripts/cpp_catalogue.py" "${TEXT}/text.cpp" ${NAMPLIVI_CATALOGUES} ${ARGN}
    VERBATIM)
  target_sources(${target} PRIVATE "${TEXT}/text.cpp" "${NAMPLIVI_CATALOGUE_DIR}/namplivi_catalogue.inc")
  target_include_directories(${target} PRIVATE "${NAMPLIVI_CATALOGUE_DIR}")
  target_include_directories(${target} PUBLIC "${TEXT}")
endfunction()

add_library(NampliviEngine SHARED ${ENGINE}/engine.cpp ${NAMPLIVI_DEVICE_SOURCES}
  ${ENGINE}/allocation.cpp ${ENGINE}/allocation_selftest.cpp ${NAM_SRC}
  ${ENGINE}/effects/noise_gate.cpp ${ENGINE}/effects/tone_stack.cpp ${ENGINE}/effects/ir.cpp
  ${ENGINE}/effects/compressor.cpp ${ENGINE}/effects/pedal_compressor.cpp ${ENGINE}/effects/reverb.cpp ${ENGINE}/effects/delay.cpp)
target_include_directories(NampliviEngine SYSTEM PRIVATE ${CORE} ${CORE}/Dependencies/nlohmann ${ROOT}/third_party/eigen ${ROOT}/third_party/AudioDSPTools)
set_source_files_properties(${NAM_SRC} ${ENGINE}/allocation_selftest.cpp PROPERTIES COMPILE_OPTIONS "${NAMPLIVI_FORCE_INCLUDE}${ENGINE}/nam_allocation_hooks.h")
target_compile_options(NampliviEngine PRIVATE ${NAMPLIVI_CXX_OPTIONS})
# ASIO, with the ASIO headers JUCE bundles, is the application's engine's only driver: in a DAW
# the host holds the driver, so the plugin compiles none. JUCE's ASIO device is compiled by
# asio_device.cpp (NAMPLIVI_ASIO), not by the module (JUCE_ASIO=0): two copies of it would clash.
target_compile_definitions(NampliviEngine PRIVATE JUCE_USE_CURL=0 JUCE_WEB_BROWSER=0 JUCE_STANDALONE_APPLICATION=1
  JUCE_WASAPI=0 JUCE_DIRECTSOUND=0 JUCE_ASIO=0 ${NAMPLIVI_DEVICE_DEFINITIONS} NOMINMAX WIN32_LEAN_AND_MEAN _CRT_SECURE_NO_WARNINGS=1)
target_link_libraries(NampliviEngine PRIVATE juce::juce_audio_devices juce::juce_audio_basics juce::juce_events juce::juce_cryptography)
# macOS: only the API (NAMPLIVI_API) leaves the library, as only dllexport leaves the Windows DLL.
# The loader would otherwise merge the library's inline and template code, NAM Core's registries
# among them, with a program's own copy (plugin_tests).
if(APPLE)
  set_target_properties(NampliviEngine PROPERTIES CXX_VISIBILITY_PRESET hidden VISIBILITY_INLINES_HIDDEN ON)
endif()
option(NAMPLIVI_ASAN "Address sanitizer for the offline harness" OFF)
option(NAMPLIVI_ASSERTS "Keep assertions in optimized builds" OFF)
if(NAMPLIVI_ASAN)
  execute_process(COMMAND "${CMAKE_CXX_COMPILER}" /clang:-print-resource-dir OUTPUT_VARIABLE NAMPLIVI_CLANG_RESOURCE OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
  set(NAMPLIVI_ASAN_DIR "${NAMPLIVI_CLANG_RESOURCE}/lib/windows")
  target_compile_options(NampliviEngine PRIVATE /fsanitize=address /Zi)
  target_link_options(NampliviEngine PRIVATE /INCREMENTAL:NO /DEBUG)
  target_link_libraries(NampliviEngine PRIVATE "${NAMPLIVI_ASAN_DIR}/clang_rt.asan_dynamic-x86_64.lib")
  target_link_options(NampliviEngine PRIVATE /include:__asan_seh_interceptor "/wholearchive:${NAMPLIVI_ASAN_DIR}/clang_rt.asan_dynamic_runtime_thunk-x86_64.lib")
  add_custom_command(TARGET NampliviEngine POST_BUILD COMMAND ${CMAKE_COMMAND} -E copy_if_different "${NAMPLIVI_ASAN_DIR}/clang_rt.asan_dynamic-x86_64.dll" "$<TARGET_FILE_DIR:NampliviEngine>")
endif()
if(NAMPLIVI_ASSERTS)
  target_compile_options(NampliviEngine PRIVATE ${NAMPLIVI_KEEP_ASSERTS})
endif()
# The engine again, with its test hooks, for engine_tests alone: the application's DLL has none.
get_target_property(NAMPLIVI_ENGINE_ALL_SOURCES NampliviEngine SOURCES)
add_library(NampliviEngineTests SHARED ${NAMPLIVI_ENGINE_ALL_SOURCES})
target_include_directories(NampliviEngineTests SYSTEM PRIVATE $<TARGET_PROPERTY:NampliviEngine,INCLUDE_DIRECTORIES>)
target_compile_definitions(NampliviEngineTests PRIVATE $<TARGET_PROPERTY:NampliviEngine,COMPILE_DEFINITIONS> NAMPLIVI_TEST_HOOKS=1)
target_compile_options(NampliviEngineTests PRIVATE $<TARGET_PROPERTY:NampliviEngine,COMPILE_OPTIONS>)
target_link_options(NampliviEngineTests PRIVATE $<TARGET_PROPERTY:NampliviEngine,LINK_OPTIONS>)
target_link_libraries(NampliviEngineTests PRIVATE juce::juce_audio_devices juce::juce_audio_basics juce::juce_events juce::juce_cryptography)
if(APPLE)
  set_target_properties(NampliviEngineTests PROPERTIES CXX_VISIBILITY_PRESET hidden VISIBILITY_INLINES_HIDDEN ON)
endif()
if(NAMPLIVI_ASAN)
  target_link_libraries(NampliviEngineTests PRIVATE "${NAMPLIVI_ASAN_DIR}/clang_rt.asan_dynamic-x86_64.lib")
endif()
add_executable(engine_tests ${ENGINE_TESTS}/engine_tests.cpp)
target_include_directories(engine_tests PRIVATE ${ENGINE} ${CORE}/Dependencies/nlohmann)
target_compile_options(engine_tests PRIVATE ${NAMPLIVI_CXX_OPTIONS})
# The room level tests play through two of NAM Core's example models, trained amplifiers.
target_compile_definitions(engine_tests PRIVATE NAMPLIVI_TEST_HOOKS=1 NAMPLIVI_CORE_MODELS="${CORE}/example_models")
target_link_libraries(engine_tests PRIVATE NampliviEngineTests)
if(NAMPLIVI_ASAN)
  target_compile_options(engine_tests PRIVATE /fsanitize=address /Zi)
  target_link_options(engine_tests PRIVATE /INCREMENTAL:NO /DEBUG)
  target_link_libraries(engine_tests PRIVATE "${NAMPLIVI_ASAN_DIR}/clang_rt.asan_dynamic-x86_64.lib")
  target_link_options(engine_tests PRIVATE /include:__asan_seh_interceptor "/wholearchive:${NAMPLIVI_ASAN_DIR}/clang_rt.asan_dynamic_runtime_thunk-x86_64.lib")
endif()

# The effect benches: each effect against its reference, sample by sample. Each is a program of
# its own because each replaces the global allocator to count what its effect allocates. The
# effects' texts go through tr(), on JUCE's strings: each bench takes the English catalogue below.
function(namplivi_bench name)
  add_executable(${name} ${ARGN})
  target_include_directories(${name} PRIVATE ${ENGINE})
  target_compile_options(${name} PRIVATE ${NAMPLIVI_CXX_OPTIONS} ${NAMPLIVI_KEEP_ASSERTS})
  target_link_libraries(${name} PRIVATE juce::juce_core)
  target_compile_definitions(${name} PRIVATE JUCE_USE_CURL=0 JUCE_WEB_BROWSER=0 JUCE_STANDALONE_APPLICATION=1
    NOMINMAX WIN32_LEAN_AND_MEAN _CRT_SECURE_NO_WARNINGS=1)
endfunction()
set(BENCHES "${ENGINE_TESTS}/effects")
namplivi_bench(compressor_tests ${BENCHES}/compressor/compressor_tests.cpp ${BENCHES}/compressor/reference.cpp
  ${BENCHES}/compressor/memory_probe.cpp ${ENGINE}/effects/compressor.cpp)
target_compile_options(compressor_tests PRIVATE ${NAMPLIVI_PRECISE_FP})
namplivi_bench(delay_tests ${BENCHES}/delay/delay_tests.cpp ${BENCHES}/delay/memory_probe.cpp ${ENGINE}/effects/delay.cpp)
namplivi_bench(ir_tests ${BENCHES}/ir/ir_tests.cpp ${BENCHES}/ir/memory_probe.cpp ${ENGINE}/effects/ir.cpp)
namplivi_bench(reverb_tests ${BENCHES}/reverb/reverb_tests.cpp ${BENCHES}/reverb/reference.cpp ${BENCHES}/reverb/juce_reference.cpp
  ${BENCHES}/reverb/memory_probe.cpp ${ENGINE}/effects/reverb.cpp)
target_compile_options(reverb_tests PRIVATE ${NAMPLIVI_PRECISE_FP})
target_link_libraries(reverb_tests PRIVATE juce::juce_audio_basics)
# The tone stack's reference is NAM's own ToneStack, on AudioDSPTools' filters, copied as they are.
set(TONE_REFERENCE "${BENCHES}/tone/reference")
namplivi_bench(tone_tests ${BENCHES}/tone/tone_tests.cpp ${ENGINE}/effects/tone_stack.cpp ${ENGINE}/allocation.cpp
  ${TONE_REFERENCE}/NeuralAmpModeler/ToneStack.cpp ${TONE_REFERENCE}/AudioDSPTools/dsp/RecursiveLinearFilter.cpp
  ${TONE_REFERENCE}/AudioDSPTools/dsp/dsp.cpp)
# The parameter mailbox under concurrent readers, and the gain smoother at the rate bounds.
namplivi_bench(parameter_concurrency_tests ${ENGINE_TESTS}/parameter_concurrency_tests.cpp)
# The tuner: its pitch estimate, its note lock, its tone and its analysis thread.
namplivi_bench(tuner_tests ${ENGINE_TESTS}/tuner_tests.cpp)

# The engine's pass: `ctest --test-dir build/cmake/<config>` runs engine_tests and the benches.
set(ENGINE_BENCHES compressor_tests delay_tests ir_tests reverb_tests tone_tests parameter_concurrency_tests tuner_tests)
enable_testing()
foreach(test engine_tests ${ENGINE_BENCHES})
  add_test(NAME ${test} COMMAND ${test})
endforeach()

# The round trip through a loopback cable on a real ASIO driver: the application's engine, ASIO
# compiled in, with the test hooks, in one program of its own.
add_executable(loopback_tests ${ENGINE_TESTS}/loopback_tests.cpp ${NAMPLIVI_ENGINE_ALL_SOURCES})
target_include_directories(loopback_tests PRIVATE ${ENGINE})
target_include_directories(loopback_tests SYSTEM PRIVATE ${CORE} ${CORE}/Dependencies/nlohmann ${ROOT}/third_party/eigen ${ROOT}/third_party/AudioDSPTools)
target_compile_options(loopback_tests PRIVATE ${NAMPLIVI_CXX_OPTIONS})
target_compile_definitions(loopback_tests PRIVATE $<TARGET_PROPERTY:NampliviEngine,COMPILE_DEFINITIONS> NAMPLIVI_TEST_HOOKS=1)
target_link_libraries(loopback_tests PRIVATE juce::juce_audio_devices juce::juce_audio_basics juce::juce_events juce::juce_cryptography)

# The VST3 plugin and its tests. The plugin compiles the engine's own sources, with the engine's
# options and code generation flags, so that both render the same chain identically.
option(NAMPLIVI_PLUGIN "Build the VST3 plugin and its tests" ON)

if(NAMPLIVI_PLUGIN)
  set(NAMPLIVI_ENGINE_SOURCES ${NAMPLIVI_ENGINE_ALL_SOURCES})
  list(REMOVE_ITEM NAMPLIVI_ENGINE_SOURCES ${NAM_SRC})
  # NAM Core registers its architectures from static objects that nothing references: inside a
  # static library the linker would drop them. As an object library they enter each binary whole.
  add_library(NampliviNam OBJECT ${NAM_SRC})
  target_include_directories(NampliviNam SYSTEM PRIVATE ${CORE} ${CORE}/Dependencies/nlohmann ${ROOT}/third_party/eigen)
  target_compile_options(NampliviNam PRIVATE ${NAMPLIVI_CXX_OPTIONS})
  target_compile_definitions(NampliviNam PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN _CRT_SECURE_NO_WARNINGS=1)
  # The codes name the plugin in every host session that holds it: they never change.
  juce_add_plugin(NampliviPlugin
    COMPANY_NAME "Namplivi"
    PLUGIN_MANUFACTURER_CODE Nmlv
    PLUGIN_CODE Nplv
    FORMATS ${NAMPLIVI_PLUGIN_FORMATS}
    ${NAMPLIVI_PLUGIN_OPTIONS}
    PRODUCT_NAME "Namplivi"
    IS_SYNTH FALSE
    NEEDS_MIDI_INPUT FALSE
    NEEDS_MIDI_OUTPUT FALSE
    VST3_CATEGORIES Fx Distortion
    COPY_PLUGIN_AFTER_BUILD FALSE
    NEEDS_WEB_BROWSER FALSE
    NEEDS_CURL FALSE)
  target_sources(NampliviPlugin PRIVATE ${PLUGIN}/processor.cpp ${PLUGIN}/editor.cpp ${PLUGIN}/state_package.cpp ${PLUGIN}/link.cpp ${PLUGIN}/host_focus.cpp)
  # The embedded engine speaks the plugin's language: its texts join the plugin's catalogue.
  file(GLOB_RECURSE NAMPLIVI_ENGINE_TEXTS CONFIGURE_DEPENDS "${ENGINE}/*.cpp" "${ENGINE}/*.h")
  list(FILTER NAMPLIVI_ENGINE_TEXTS EXCLUDE REGEX "^(${TEXT}|${ENGINE_TESTS})/")
  namplivi_catalogue(NampliviPlugin ${PLUGIN}/processor.cpp ${PLUGIN}/editor.cpp ${PLUGIN}/state_package.cpp ${PLUGIN}/link.cpp ${NAMPLIVI_ENGINE_TEXTS})
  target_include_directories(NampliviPlugin PUBLIC ${ENGINE} ${PLUGIN})
  target_include_directories(NampliviPlugin SYSTEM PUBLIC ${CORE} ${CORE}/Dependencies/nlohmann ${ROOT}/third_party/eigen ${ROOT}/third_party/AudioDSPTools)
  target_compile_options(NampliviPlugin PRIVATE ${NAMPLIVI_CXX_OPTIONS})
  target_compile_definitions(NampliviPlugin PUBLIC JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0 JUCE_VST3_CAN_REPLACE_VST2=0
    JUCE_WASAPI=0 JUCE_DIRECTSOUND=0 JUCE_ASIO=0 NOMINMAX WIN32_LEAN_AND_MEAN _CRT_SECURE_NO_WARNINGS=1 NAMPLIVI_EMBEDDED=1)
  target_link_libraries(NampliviPlugin PRIVATE juce::juce_audio_utils juce::juce_audio_devices juce::juce_cryptography)
  # The embedded engine twice, each with the plugin's hooks file: the plugin's, and the tests',
  # which alone has the test hooks.
  foreach(NAMPLIVI_COPY NampliviPluginEngine NampliviPluginEngineTests)
    add_library(${NAMPLIVI_COPY} OBJECT ${NAMPLIVI_ENGINE_SOURCES} ${PLUGIN}/test_hooks.cpp)
    target_include_directories(${NAMPLIVI_COPY} PRIVATE $<TARGET_PROPERTY:NampliviPlugin,INCLUDE_DIRECTORIES>)
    target_compile_definitions(${NAMPLIVI_COPY} PRIVATE $<TARGET_PROPERTY:NampliviPlugin,COMPILE_DEFINITIONS>)
    target_compile_options(${NAMPLIVI_COPY} PRIVATE ${NAMPLIVI_CXX_OPTIONS})
  endforeach()
  target_compile_definitions(NampliviPluginEngineTests PRIVATE NAMPLIVI_TEST_HOOKS=1)
  foreach(NAMPLIVI_FORMAT ${NAMPLIVI_PLUGIN_FORMATS})
    target_link_libraries(NampliviPlugin_${NAMPLIVI_FORMAT} PRIVATE NampliviNam NampliviPluginEngine)
  endforeach()
  # The tests drive the plugin's shared code directly, and load NampliviEngine.dll for reference renders.
  add_executable(plugin_tests ${PLUGIN}/tests/plugin_tests.cpp)
  add_dependencies(plugin_tests NampliviEngine NampliviPlugin_VST3)
  target_link_libraries(plugin_tests PRIVATE NampliviPlugin NampliviNam NampliviPluginEngineTests)
  target_include_directories(plugin_tests PRIVATE $<TARGET_PROPERTY:NampliviPlugin,INCLUDE_DIRECTORIES>)
  target_compile_definitions(plugin_tests PRIVATE $<TARGET_PROPERTY:NampliviPlugin,COMPILE_DEFINITIONS>
    NAMPLIVI_PLUGIN_BINARY="$<TARGET_FILE:NampliviPlugin_VST3>" NAMPLIVI_REPOSITORY="${ROOT}" NAMPLIVI_TEST_HOOKS=1)
  target_compile_options(plugin_tests PRIVATE ${NAMPLIVI_CXX_OPTIONS})
  # The bundle again beside NampliviEngine.dll, at a path that does not depend on JUCE's layout:
  # the release assembly and the tests take it there.
  set(NAMPLIVI_BUNDLE "${CMAKE_BINARY_DIR}/Namplivi.vst3")
  add_custom_target(NampliviBundle ALL
    COMMAND "${CMAKE_COMMAND}" -E rm -rf "${NAMPLIVI_BUNDLE}"
    COMMAND "${CMAKE_COMMAND}" -E copy_directory "${CMAKE_BINARY_DIR}/NampliviPlugin_artefacts/$<CONFIG>/VST3/Namplivi.vst3" "${NAMPLIVI_BUNDLE}"
    VERBATIM)
  add_dependencies(NampliviBundle NampliviPlugin_VST3)
endif()

# The application's engine and its tests share one catalogue, which holds none of the
# engine's texts: its reasons stay in English, for the application to translate
# (namplivi_error_reason). Given last, so that no target above copies text.cpp from the engine's sources.
namplivi_catalogue(NampliviEngine)
add_custom_target(NampliviEnglishCatalogue DEPENDS "${CMAKE_CURRENT_BINARY_DIR}/catalogue/NampliviEngine/namplivi_catalogue.inc")
foreach(NAMPLIVI_ENGLISH NampliviEngineTests loopback_tests engine_tests ${ENGINE_BENCHES})
  target_sources(${NAMPLIVI_ENGLISH} PRIVATE "${TEXT}/text.cpp")
  target_include_directories(${NAMPLIVI_ENGLISH} PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/catalogue/NampliviEngine" "${TEXT}")
  add_dependencies(${NAMPLIVI_ENGLISH} NampliviEnglishCatalogue)
endforeach()
# engine_tests compiles the engine's headers, whose texts go through tr().
# The drift tests drive the separate output's buffer, whose interpolator is JUCE's.
target_link_libraries(engine_tests PRIVATE juce::juce_core juce::juce_audio_basics)
target_compile_definitions(engine_tests PRIVATE JUCE_USE_CURL=0 JUCE_WEB_BROWSER=0 NOMINMAX WIN32_LEAN_AND_MEAN _CRT_SECURE_NO_WARNINGS=1)
