#!/usr/bin/env python
"""Keeps Namplivi's catalogues (`crates/namplivi-core/po/<language>.po`) in line with the template
`crates/namplivi-core/po/namplivi-core.pot`. The languages are the catalogues found in that folder.

  python -I -X utf8 scripts/po.py missing         the template's msgids each catalogue lacks
  python -I -X utf8 scripts/po.py show <text>     a string in every language (exact msgid, else
                                                those containing the text, case ignored)
  python -I -X utf8 scripts/po.py add <file.json>
  python -I -X utf8 scripts/po.py add-language <language> <file.json>
  python -I -X utf8 scripts/po.py check           duplicates, %s and lexicon breaches
  python -I -X utf8 scripts/po.py sort            puts each catalogue in template order, with the
                                                template's `#.` notes for the translators

The template first: after a new `t()`, or a new `tr()` of the native code (engine/text/text.h),
regenerate it with
`NAMPLIVI_UPDATE_POT=1 cargo test -p namplivi-core the_template_lists_every_string_of_the_code`
(the variable set for that command; in PowerShell, `$env:NAMPLIVI_UPDATE_POT=1`). xgettext makes
it, so GNU gettext must be on the PATH.
The tool reads only the template: a string missing from the template does not exist for it.

`add` reads a UTF-8 JSON list, one object per string, with the msgid and every language:

  [{"msgid": "Mute this lane", "fr": "Couper cette voie"}]

It refuses the whole batch, writing nothing, if a msgid is missing from the template or already in
a catalogue, if a language is missing, if the {0}, the %s or the number of & differ from the
English, or if a translation breaks the lexicon. Each entry goes after the one that precedes it in
the template, with the template's comments (a `// TRANSLATORS:` note of the code becomes `#.`): two
branches that add strings at once each write next to their own neighbours, not both at the end of
the file.

`add-language` gives one language its translations of strings the template already holds, in the
same JSON with that language alone:

  python -I -X utf8 scripts/po.py add-language de de.json
  [{"msgid": "Mute this lane", "de": "Diese Spur stummschalten"}]

It refuses the whole batch for the same reasons as `add`, except that it refuses only a msgid
that language already translates: one with a msgstr that is neither empty nor fuzzy. It writes
into that language's catalogue alone: an entry already there without a translation, or fuzzy, is
filled in place and loses its fuzzy flag; any other goes where `add` places entries. A language
without a catalogue gets one, made from the template's header; the lexicon must already have its
column, so that its terms are checked from the first string.

`check` and both `add` commands read the lexicon in `crates/namplivi-core/src/lexicon.rs`; if the
tool cannot read it, it says so and leaves that check to
`cargo test -p namplivi-core every_catalogue_uses_the_lexicon`, which is authoritative.

`--locale <folder>` (before the command) names another catalogue folder, for the tests
(`python -I -X utf8 scripts/test_po.py`). Exit code: 0 when all is well, 1 when `missing` or `check`
find something, 2 when a command is refused. Files keep their line endings; the output is UTF-8.
"""

import json
import os
import re
import sys
import unicodedata

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LEXICON = os.path.join(ROOT, "crates", "namplivi-core", "src", "lexicon.rs")
TEMPLATE = "namplivi-core.pot"
# A catalogue code names a file: nothing that could leave the folder.
LANGUAGE_CODE = re.compile(r"[a-z]{2,3}(_[A-Z]{2})?")


class Refused(Exception):
    pass


def unquote(text):
    if not (text.startswith('"') and text.endswith('"')):
        raise Refused(f"unquoted string: {text}")
    out, chars = [], iter(text[1:-1])
    for c in chars:
        if c != "\\":
            out.append(c)
            continue
        e = next(chars, "")
        out.append({"n": "\n", "t": "\t", '"': '"', "\\": "\\"}.get(e) or "")
        if e not in 'nt"\\':
            raise Refused(f"unknown escape \\{e}")
    return "".join(out)


def quote(text):
    return '"' + "".join({"\n": "\\n", "\t": "\\t", '"': '\\"', "\\": "\\\\"}.get(c, c) for c in text) + '"'


class Catalogue:
    """A catalogue as blocks of lines separated by blank lines; the first block is the header."""

    def __init__(self, path, raw=None):
        self.path = path
        if raw is None:
            with open(path, "rb") as f:
                raw = f.read().decode("utf-8")
        self.newline = "\r\n" if "\r\n" in raw else "\n"
        # An entry ends at a blank line, or where a comment or a msgid follows its msgstr: a blank
        # line may be missing. Saving writes it back.
        self.blocks, block = [], []
        for line in raw.replace("\r\n", "\n").split("\n"):
            done = any(l.startswith("msgstr") for l in block)
            if not line.strip() or (done and line.startswith(("#", "msgid"))):
                if block:
                    self.blocks.append(block)
                block = [line] if line.strip() else []
            else:
                block.append(line)
        if block:
            self.blocks.append(block)

    @staticmethod
    def field(block, keyword):
        value, inside = None, False
        for line in block:
            if line.startswith(keyword + " "):
                value, inside = unquote(line[len(keyword) + 1:].strip()), True
            elif inside and line.startswith('"'):
                value += unquote(line.strip())
            else:
                inside = False
        return value

    def entries(self):
        """(msgid, msgstr, block) of every entry but the header, in file order."""
        for block in self.blocks:
            msgid = self.field(block, "msgid")
            if msgid:
                yield msgid, self.field(block, "msgstr"), block

    def msgids(self):
        return [m for m, _, _ in self.entries()]

    def save(self):
        text = "\n\n".join("\n".join(b) for b in self.blocks) + "\n"
        with open(self.path, "wb") as f:
            f.write(text.replace("\n", self.newline).encode("utf-8"))


def is_template_comment(line):
    return line.startswith(("#:", "#."))


class Locale:
    def __init__(self, folder):
        self.folder = folder
        self.template = Catalogue(os.path.join(folder, TEMPLATE))
        self.order = self.template.msgids()
        # The template's comments of an entry: its `#.` notes for the translators, and `#:`
        # references if it ever has some.
        self.references = {m: [l for l in b if is_template_comment(l)] for m, _, b in self.template.entries()}
        self.catalogues = {}
        for name in sorted(os.listdir(folder)):
            language, extension = os.path.splitext(name)
            if extension == ".po":
                self.catalogues[language] = Catalogue(os.path.join(folder, name))

    @property
    def languages(self):
        return list(self.catalogues)

    def new_catalogue(self, language):
        """An empty catalogue for `language`, its header made from the template's."""
        header = [f"# {language} translation of Namplivi.", 'msgid ""', 'msgstr ""']
        fields = [f"Language: {language}\n"]
        for line in self.template.blocks[0]:
            if not line.startswith('"'):
                continue
            value = unquote(line)
            # Only the encoding: xgettext's other fields are placeholders (names, dates, plural
            # forms) that the translation states, not the template.
            if value.split(":", 1)[0] in ("MIME-Version", "Content-Type", "Content-Transfer-Encoding"):
                fields.append(value.replace("charset=CHARSET", "charset=UTF-8"))
        if not any(f.startswith("Content-Type:") for f in fields):
            fields.append("Content-Type: text/plain; charset=UTF-8\n")
        header += [quote(f) for f in fields]
        raw = self.template.newline.join(header) + self.template.newline
        return Catalogue(os.path.join(self.folder, f"{language}.po"), raw)


def missing(locale):
    found = False
    for language, catalogue in locale.catalogues.items():
        present = set(catalogue.msgids())
        for msgid in locale.order:
            if msgid not in present:
                print(f"{language}\t{msgid}")
                found = True
    return 1 if found else 0


def show(locale, text):
    if text in locale.order:
        chosen = [text]
    else:
        folded = text.casefold()
        chosen = [m for m in locale.order if folded in m.casefold()]
    if not chosen:
        print(f"no msgid of the template contains {text!r}")
        return 1
    tables = {l: {m: s for m, s, _ in c.entries()} for l, c in locale.catalogues.items()}
    for msgid in chosen:
        print(f"en: {msgid}")
        for language in locale.languages:
            print(f"{language}: {tables[language].get(msgid, '(absent)')}")
        print()
    return 0


def placeholders(text):
    return sorted(set(re.findall(r"\{\d\}", text)))


def fills(text):
    # What a dependency's own code replaces in a string it translates through our catalogues.
    return text.count("%s")


def is_fuzzy(block):
    return any(line.startswith("#,") and "fuzzy" in (f.strip() for f in line[2:].split(",")) for line in block)


def fill(block, text):
    """Gives the entry `block` the translation `text`, in place, without its fuzzy flag nor the
    previous msgid that a fuzzy entry keeps in its `#|` lines."""
    out, inside = [], False
    for line in block:
        if line.startswith("#|"):
            continue
        if line.startswith("#,"):
            flags = [f.strip() for f in line[2:].split(",") if f.strip() and f.strip() != "fuzzy"]
            if flags:
                out.append("#, " + ", ".join(flags))
            continue
        if line.startswith("msgstr "):
            out.append(f"msgstr {quote(text)}")
            inside = True
            continue
        if inside and line.startswith('"'):
            continue
        inside = False
        out.append(line)
    block[:] = out


def mnemonics(text):
    return text.replace("&&", "").count("&")


def read_lexicon():
    """The lexicon of lexicon.rs as (its languages, [(english forms, {language: forms})]), or None
    if it cannot be read."""
    try:
        with open(LEXICON, encoding="utf-8") as f:
            source = f.read().split("#[cfg(test)]")[0]
    except OSError:
        return None
    declared = re.search(r"^pub const LANGUAGES: \[&str; \d+\] = \[([^\[\]]*)\];", source, re.M)
    if not declared:
        return None
    languages = re.findall(r'"([^"\\]*)"', declared.group(1))
    terms = []
    for start in re.finditer(r"^\s+term\(", source, re.M):
        # The call's arguments, up to its closing parenthesis; the strings hold no quote nor bracket.
        depth, end = 1, start.end()
        while depth and end < len(source):
            depth += {"(": 1, ")": -1}.get(source[end], 0)
            end += 1
        call = source[start.end() : end - 1]
        arrays = re.findall(r"&\[([^\[\]]*)\]", call)
        lists = [re.findall(r'"([^"\\]*)"', a) for a in arrays]
        # Anything but string arrays, brackets and commas means a shape this reading does not know.
        rest = re.sub(r'"[^"\\]*"', "", call)
        if len(lists) != len(languages) + 1 or not all(lists) or re.sub(r"[\s&\[\],]", "", rest):
            return None
        terms.append((lists[0], dict(zip(languages, lists[1:]))))
    return (languages, terms) if languages and terms else None


def has_word(text, word):
    start = 0
    while (at := text.find(word, start)) >= 0:
        before = text[at - 1] if at else ""
        after = text[at + len(word)] if at + len(word) < len(text) else ""
        if not before.isalnum() and not after.isalnum():
            return True
        start = at + 1
    return False


def breaches(lexicon, english, language, translated):
    """The terms `english` holds and `translated` misses; nothing for a language without a column,
    which the callers report apart."""
    languages, terms = lexicon
    if language not in languages:
        return []
    lower = translated.lower()
    found = []
    for forms, translations in terms:
        word = next((w for w in forms if has_word(english, w)), None)
        if word and not any(f.lower() in lower for f in translations.get(language, [])):
            found.append(word)
    return found


def unreadable_lexicon():
    print(
        "the tool cannot read the lexicon: this check is left to "
        "`cargo test -p namplivi-core every_catalogue_uses_the_lexicon`",
        file=sys.stderr,
    )


def no_column(language):
    return f"the lexicon has no column for {language}: add its forms to lexicon.rs first"


def check(locale):
    problems = []
    for language, catalogue in locale.catalogues.items():
        seen = set()
        for msgid in catalogue.msgids():
            if msgid in seen:
                problems.append(f"{language}\ttwice: {msgid}")
            seen.add(msgid)
    for language, catalogue in locale.catalogues.items():
        for msgid, msgstr, _ in catalogue.entries():
            if msgstr and fills(msgstr) != fills(msgid):
                problems.append(f"{language}\tthe number of %s differs: {msgid!r} -> {msgstr!r}")
    lexicon = read_lexicon()
    if lexicon is None:
        unreadable_lexicon()
    else:
        for language, catalogue in locale.catalogues.items():
            if language not in lexicon[0]:
                problems.append(f"{language}\t{no_column(language)}")
                continue
            for msgid, msgstr, _ in catalogue.entries():
                for word in breaches(lexicon, msgid, language, msgstr or ""):
                    problems.append(f"{language}\tlexicon, {word!r}: {msgid!r} -> {msgstr!r}")
    for line in problems:
        print(line)
    return 1 if problems else 0


def insert(locale, catalogue, msgid, block):
    """Puts `block` after the entry that precedes `msgid` in the template and is in `catalogue`."""
    at = locale.order.index(msgid)
    position = {m: i for i, (m, _, _) in enumerate(catalogue.entries())}
    previous = next((position[m] for m in reversed(locale.order[:at]) if m in position), None)
    # Block indexes: the header is block 0, entry i is block i + 1.
    catalogue.blocks.insert(1 if previous is None else previous + 2, block)


def read_batch(path):
    with open(path, encoding="utf-8") as f:
        entries = json.load(f)
    if not isinstance(entries, list) or not all(isinstance(e, dict) for e in entries):
        raise Refused("the file must hold a list of objects")
    return entries


def translation_problems(lexicon, msgid, language, text):
    """What `add` and `add-language` refuse in one translation."""
    problems = []
    if placeholders(text) != placeholders(msgid):
        problems.append(f"{msgid!r}: the {{n}} differ in {language}")
    if fills(text) != fills(msgid):
        problems.append(f"{msgid!r}: the number of %s differs in {language}")
    if mnemonics(text) != mnemonics(msgid):
        problems.append(f"{msgid!r}: the number of & differs in {language}")
    if lexicon is not None:
        for word in breaches(lexicon, msgid, language, text):
            problems.append(f"{msgid!r}: lexicon, {word!r} missing in {language} ({text!r})")
    return problems


def batch_problems(locale, entries, languages, catalogues, lexicon):
    """What `add` and `add-language` refuse in a batch: `catalogues` are, for each language, the
    msgids it may not receive again."""
    problems, seen = [], set()
    if lexicon is not None:
        problems += [no_column(language) for language in languages if language not in lexicon[0]]
    for entry in entries:
        msgid = entry.get("msgid")
        if not msgid:
            problems.append(f"object without a msgid: {entry}")
            continue
        if msgid in seen:
            problems.append(f"twice in the file: {msgid!r}")
        seen.add(msgid)
        if msgid not in locale.order:
            problems.append(
                f"not in the template: {msgid!r}; regenerate it first (NAMPLIVI_UPDATE_POT=1, see the help)"
            )
        for language in languages:
            text = entry.get(language)
            if not text:
                problems.append(f"{msgid!r}: missing language, {language}")
                continue
            if msgid in catalogues[language]:
                problems.append(f"{msgid!r}: already in {language}")
            problems += translation_problems(lexicon, msgid, language, text)
        unknown = set(entry) - {"msgid", *languages}
        if unknown:
            problems.append(f"{msgid!r}: unknown keys {sorted(unknown)}")
    return problems


def write_batch(locale, catalogue, language, entries):
    present = {m: b for m, _, b in catalogue.entries()}
    for entry in entries:
        msgid = entry["msgid"]
        if msgid in present:
            fill(present[msgid], entry[language])
            continue
        block = [*locale.references[msgid], f"msgid {quote(msgid)}", f"msgstr {quote(entry[language])}"]
        insert(locale, catalogue, msgid, block)
    catalogue.save()


def add(locale, path):
    entries = read_batch(path)
    if not locale.catalogues:
        raise Refused("no catalogue: add-language starts a language")
    lexicon = read_lexicon()
    present = {l: set(c.msgids()) for l, c in locale.catalogues.items()}
    problems = batch_problems(locale, entries, locale.languages, present, lexicon)
    if problems:
        raise Refused("nothing written:\n" + "\n".join(problems))
    if lexicon is None:
        print("the tool cannot read the lexicon: cargo test will check it", file=sys.stderr)
    for language, catalogue in locale.catalogues.items():
        write_batch(locale, catalogue, language, entries)
    print(f"{len(entries)} string(s) added to the {len(locale.catalogues)} catalogue(s)")
    return 0


def add_language(locale, language, path):
    if not LANGUAGE_CODE.fullmatch(language):
        raise Refused(f"not a catalogue code: {language!r} (fr, de, pt_BR...)")
    entries = read_batch(path)
    catalogue = locale.catalogues.get(language)
    created = catalogue is None
    if created:
        catalogue = locale.new_catalogue(language)
    lexicon = read_lexicon()
    present = {language: {m for m, s, b in catalogue.entries() if s and not is_fuzzy(b)}}
    problems = batch_problems(locale, entries, [language], present, lexicon)
    if problems:
        raise Refused("nothing written:\n" + "\n".join(problems))
    if lexicon is None:
        print("the tool cannot read the lexicon: cargo test will check it", file=sys.stderr)
    write_batch(locale, catalogue, language, entries)
    made = f", in a new catalogue {os.path.basename(catalogue.path)}" if created else ""
    print(f"{len(entries)} string(s) added to {language}{made}")
    return 0


def sort(locale):
    rank = {m: i for i, m in enumerate(locale.order)}
    for catalogue in locale.catalogues.values():
        header, rest = catalogue.blocks[0], catalogue.blocks[1:]
        keyed = []
        for i, block in enumerate(rest):
            msgid = Catalogue.field(block, "msgid")
            if msgid in rank:
                # The comments follow the template's, as msgmerge would.
                block = [*locale.references[msgid], *(l for l in block if not is_template_comment(l))]
            keyed.append((rank.get(msgid, len(rank)), i, block))
        catalogue.blocks = [header, *(b for _, _, b in sorted(keyed))]
        catalogue.save()
    return 0


def main(argv):
    folder = os.path.join(ROOT, "crates", "namplivi-core", "po")
    if argv[:1] == ["--locale"] and len(argv) > 1:
        folder, argv = argv[1], argv[2:]
    commands = {"missing": 0, "show": 1, "add": 1, "add-language": 2, "check": 0, "sort": 0}
    if not argv or argv[0] not in commands or len(argv) != commands[argv[0]] + 1:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        locale = Locale(folder)
        command, args = argv[0], argv[1:]
        if command == "missing":
            return missing(locale)
        if command == "show":
            return show(locale, unicodedata.normalize("NFC", args[0]))
        if command == "add":
            return add(locale, args[0])
        if command == "add-language":
            return add_language(locale, args[0], args[1])
        if command == "check":
            return check(locale)
        return sort(locale)
    except Refused as refusal:
        print(refusal, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    sys.stderr.reconfigure(encoding="utf-8", newline="\n")
    sys.exit(main(sys.argv[1:]))
