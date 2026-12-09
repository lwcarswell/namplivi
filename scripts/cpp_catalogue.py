#!/usr/bin/env python
"""Writes the translations of a native binary's texts, read from Namplivi's catalogues, into the
header engine/text/text.cpp includes.

  python -I -X utf8 scripts/cpp_catalogue.py <po folder> <output header> <C++ source>...

The texts are the arguments of `tr()` in the sources: one plain string literal each, as xgettext
reads them into the template (crates/namplivi-core/src/text/tests.rs). A `tr()` given anything
else stops the build: xgettext would leave it out of the template, and it would never be
translated. Each `<language>.po` of the folder becomes a catalogue, holding the texts it
translates (neither empty nor fuzzy); a text it lacks stays in English.
"""

import os
import re
import sys

CALL = re.compile(r'(?<![A-Za-z0-9_.>])tr\s*\(')
LITERAL = re.compile(r'\s*"((?:[^"\\\n]|\\.)*)"\s*\)')
DECLARATION = re.compile(r'\s*const\s+char\s*\*')


def unescape(text):
    return re.sub(r'\\(.)', lambda m: {"n": "\n", "t": "\t"}.get(m.group(1), m.group(1)), text)


def escape(text):
    return '"' + "".join({"\n": "\\n", "\t": "\\t", '"': '\\"', "\\": "\\\\"}.get(c, c) for c in text) + '"'


def strip_comments(source):
    """`source` without its comments, string literals kept."""
    return re.sub(r'//[^\n]*|/\*.*?\*/|"(?:[^"\\\n]|\\.)*"',
                  lambda m: m.group(0) if m.group(0).startswith('"') else " ", source, flags=re.S)


def texts_of(path):
    with open(path, encoding="utf-8") as f:
        code = strip_comments(f.read())
    found, problems = [], []
    for call in CALL.finditer(code):
        rest = code[call.end():]
        literal = LITERAL.match(rest)
        if literal:
            found.append(unescape(literal.group(1)))
        elif not DECLARATION.match(rest):
            line = code.count("\n", 0, call.start()) + 1
            problems.append(f"{path}({line}): tr() takes one plain string literal")
    return found, problems


def unquote(line):
    return unescape(line.strip()[1:-1])


def catalogue(path):
    """msgid -> msgstr of every translated entry that is not fuzzy."""
    entries, block = {}, []
    with open(path, encoding="utf-8") as f:
        lines = f.read().replace("\r\n", "\n").split("\n") + [""]
    for line in lines:
        if line.strip():
            block.append(line)
            continue
        fields, key, fuzzy = {}, None, False
        for entry in block:
            if entry.startswith("#,") and "fuzzy" in entry:
                fuzzy = True
            elif entry.startswith(("msgid ", "msgstr ")):
                key, value = entry.split(" ", 1)
                fields[key] = unquote(value)
            elif entry.startswith('"') and key:
                fields[key] += unquote(entry)
        if fields.get("msgid") and fields.get("msgstr") and not fuzzy:
            entries[fields["msgid"]] = fields["msgstr"]
        block = []
    return entries


def main(arguments):
    if len(arguments) < 3:
        print(__doc__, file=sys.stderr)
        return 2
    folder, output, sources = arguments[0], arguments[1], arguments[2:]
    texts, problems = [], []
    for source in sources:
        found, wrong = texts_of(source)
        problems += wrong
        texts += [t for t in dict.fromkeys(found) if t not in texts]
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    languages = sorted(f[:-3] for f in os.listdir(folder) if f.endswith(".po"))
    out = ["// Written by scripts/cpp_catalogue.py from the catalogues: not to be edited."]
    names = []
    for language in languages:
        translated = catalogue(os.path.join(folder, language + ".po"))
        name = "entries_" + re.sub(r"\W", "_", language)
        names.append((language, name))
        rows = [f"    {{{escape(t)},{escape(translated[t])}}}," for t in texts if t in translated]
        # An array is never empty: a language translating none of the texts keeps one empty entry,
        # which no lookup matches.
        out.append(f"inline constexpr Entry {name}[]={{")
        out += rows or ['    {"",""},']
        out.append("};")
    out.append("inline constexpr Catalogue catalogues[]={")
    out += [f"    {{{escape(language)},{name},{'std::size(' + name + ')'}}}," for language, name in names]
    out.append("};")
    text = "\n".join(out) + "\n"
    os.makedirs(os.path.dirname(os.path.abspath(output)), exist_ok=True)
    with open(output, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
