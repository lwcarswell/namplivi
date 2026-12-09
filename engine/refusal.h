#pragma once
#include "text.h"
#include <initializer_list>
#include <stdexcept>
#include <string>
#include <vector>

namespace namplivi {

// A refusal whose sentence has variable parts, such as a path: `pattern`, a tr() text with {0},
// {1}…, and the values that fill them; what() is the sentence filled. NampliviEngine.dll's
// catalogue holds no engine text, so there `pattern` is the English text, which the application
// translates in its own catalogue before filling it again (namplivi_error_reason).
struct Reason : std::runtime_error {
    Reason(const std::string& pattern,std::initializer_list<std::string> values)
        : std::runtime_error(npl::fill(pattern,values)),pattern(pattern),values(values) {}
    std::string pattern;
    std::vector<std::string> values;
};

}
