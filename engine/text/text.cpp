#include "text.h"
#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstring>
#include <iterator>

namespace npl {
namespace text {
// The binary's own catalogues: `catalogues`, one per language of the application.
#include "namplivi_catalogue.inc"
}

namespace {
// An index into `text::catalogues`; -1 is English.
std::atomic<int> current{-1};

std::string normal(std::string code) {
    const auto first=code.find_first_not_of(" \t\r\n"),last=code.find_last_not_of(" \t\r\n");
    code=first==std::string::npos ? std::string() : code.substr(first,last-first+1);
    for(auto& c:code)c=c=='-' ? '_' : static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return code;
}
}

std::string tr(const char* english) {
    const int index=current.load(std::memory_order_relaxed);
    if(index<0)return english;
    const auto& catalogue=text::catalogues[index];
    for(size_t i=0;i<catalogue.count;++i)
        if(std::strcmp(catalogue.entries[i].english,english)==0)return catalogue.entries[i].translated;
    return english;
}

std::string fill(std::string pattern,std::initializer_list<std::string> values) {
    size_t index=0;
    for(const auto& value:values) {
        const auto mark="{"+std::to_string(index++)+"}";
        for(auto at=pattern.find(mark);at!=std::string::npos;at=pattern.find(mark,at+value.size()))pattern.replace(at,mark.size(),value);
    }
    return pattern;
}

std::string decimalPattern() {
    // TRANSLATORS: A decimal number: {0} is the whole part, {1} the fraction. Write the decimal
    // separator of the language.
    return tr("{0}.{1}");
}

std::string decimal(const std::string& written,const std::string& pattern) {
    const auto point=written.find('.');
    if(point==std::string::npos)return written;
    return fill(pattern,{written.substr(0,point),written.substr(point+1)});
}

namespace text {

std::vector<std::string> languages() {
    std::vector<std::string> codes{"en"};
    for(const auto& catalogue:catalogues)codes.emplace_back(catalogue.language);
    return codes;
}

std::string choose(const std::vector<std::string>& wanted) {
    const auto spoken=languages();
    for(const auto& code:wanted) {
        if(normal(code).empty())continue;
        const auto exact=normal(code),primary=exact.substr(0,exact.find('_'));
        for(const auto* match:{&exact,&primary})
            for(const auto& candidate:spoken)if(normal(candidate)==*match)return candidate;
    }
    return "en";
}

// The plugin cannot call the application's Rust code: it reads the application's settings file
// itself, in the format settings.rs writes (FILE_NAME in the data folder, `key=value` lines,
// trimmed, the language under `language`). A Rust test pins that file name and that line.
std::string applicationLanguage(const juce::File& dataFolder,const std::string& system) {
    std::string chosen;
    if(dataFolder!=juce::File()) {
        juce::StringArray lines;
        lines.addLines(dataFolder.getChildFile("settings.txt").loadFileAsString());
        for(const auto& line:lines) {
            const int equals=line.indexOfChar('=');
            if(equals<0 || line.substring(0,equals).trim()!="language")continue;
            chosen=line.substring(equals+1).trim().toStdString();
        }
    }
    return choose({chosen,system});
}

std::string systemLanguage() { return juce::SystemStats::getDisplayLanguage().toStdString(); }

void setLanguage(const std::string& language) {
    int index=-1;
    for(size_t i=0;i<std::size(catalogues);++i)if(normal(catalogues[i].language)==normal(language))index=static_cast<int>(i);
    current.store(index,std::memory_order_relaxed);
}

std::string language() {
    const int index=current.load(std::memory_order_relaxed);
    return index<0 ? "en" : catalogues[index].language;
}

}
}
