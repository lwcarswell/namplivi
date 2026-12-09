#pragma once
// The native code's words, in the application's language. English is the source language: each
// text is written in English inside `tr()`, whose argument is one plain string literal. The
// application's template (crates/namplivi-core/po/namplivi-core.pot) lists these texts beside the
// Rust ones, so its catalogues translate them; at build time, scripts/cpp_catalogue.py writes the
// translations of a binary's own `tr()` texts into the header text.cpp includes
// (`namplivi_catalogue(<target> <sources>)` in CMakeLists.txt).
#include <juce_core/juce_core.h>
#include <cstddef>
#include <initializer_list>
#include <string>
#include <vector>

namespace npl {

// The translation of `english` in the current language; `english` itself when the language has
// none for it.
std::string tr(const char* english);

// `pattern` with {0}, {1}… replaced by `values`, as the application's `fill` does.
std::string fill(std::string pattern,std::initializer_list<std::string> values);

// How the current language writes a decimal number, for `decimal`. Kept, it keeps that language
// whatever language `tr()` takes later.
std::string decimalPattern();

// `written`, a number in C's notation such as "-6.5", written with `pattern`, a `decimalPattern()`.
std::string decimal(const std::string& written,const std::string& pattern=decimalPattern());

namespace text {

struct Entry { const char* english; const char* translated; };
struct Catalogue { const char* language; const Entry* entries; size_t count; };

// The languages the native code speaks: English, then each catalogue, as gettext codes.
std::vector<std::string> languages();

// The first of `wanted`, in order of precedence, that a catalogue serves, exactly or by its
// primary language ("fr" for "fr-CA"); English otherwise. The application's own rule.
std::string choose(const std::vector<std::string>& wanted);

// The language the application speaks when it starts without `--lang`: the one of its settings
// (settings.txt in its data folder, `dataFolder`), otherwise `system`. Without a data folder, or
// without readable settings, `system`.
std::string applicationLanguage(const juce::File& dataFolder,const std::string& system);

// The display language of the user's session, as a locale name such as "fr-FR", as JUCE reads it:
// on Windows, the first of the user's preferred interface languages.
std::string systemLanguage();

// The language every `tr()` uses from now on, a code `languages()` holds.
void setLanguage(const std::string& language);
std::string language();

}
}
