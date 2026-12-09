"""Tests of scripts/po.py, on a copy of the catalogues in a temporary folder.

  python -I -X utf8 scripts/test_po.py
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOL = os.path.join(ROOT, "scripts", "po.py")
LOCALE = os.path.join(ROOT, "crates", "namplivi-core", "po")
TEMPLATE = "namplivi-core.pot"
LANGUAGES = sorted(name[: -len(".po")] for name in os.listdir(LOCALE) if name.endswith(".po"))
# An entry of every catalogue, neither the first nor the last, holding the lexicon term "Lane".
SAMPLE = "Lane"
# Entries of every catalogue with a {0} and with a &.
PLACEHOLDER = "Results: {0}."
MNEMONIC = "&Add a block…"
# An entry every catalogue translates, which the tests leave as it is.
TRANSLATED = "Level"
# No string of Namplivi holds a %s, which a dependency's own code replaces: the tests that need
# one add it to their copy of the template.
FILLED = "Update to %s"


def catalogue(locale, language):
    return os.path.join(locale, f"{language}.po")


def read(path):
    with open(path, "rb") as f:
        return f.read()


def write(path, data):
    with open(path, "wb") as f:
        f.write(data)


def block_of(data, msgid):
    """The bytes of the entry of `msgid`, its comment lines and trailing blank line included."""
    key = b'\nmsgid "' + msgid.encode() + b'"\n'
    at = data.index(key)
    # The blank line before the entry may end where `key` starts, when it has no comment line.
    start = data.rindex(b"\n\n", 0, at + 1) + 2
    end = data.index(b"\n\n", at) + 2
    return start, end


def lines(data):
    """The entries' lines, but blank lines and the template's comments, which sort may rewrite."""
    return sorted(line for line in data.split(b"\n") if line.strip() and not line.startswith((b"#:", b"#.")))


def msgids(text):
    """The msgids in file order, each with its continuation lines joined: xgettext splits a msgid
    after each newline escape, a hand-written catalogue may not."""
    out, inside = [], False
    for line in text.splitlines():
        if line.startswith("msgid "):
            out.append(line[len("msgid "):].strip()[1:-1])
            inside = True
        elif inside and line.startswith('"'):
            out[-1] += line.strip()[1:-1]
        else:
            inside = False
    return out


def translation(data, msgid):
    start, end = block_of(data, msgid)
    for line in data[start:end].decode().splitlines():
        if line.startswith("msgstr "):
            return json.loads(line[len("msgstr "):])
    raise AssertionError(msgid)


class Po(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.locale = os.path.join(self.dir, "locale")
        shutil.copytree(LOCALE, self.locale, ignore=shutil.ignore_patterns("*.mo"))

    def tearDown(self):
        shutil.rmtree(self.dir)

    def run_tool(self, *args):
        result = subprocess.run(
            [sys.executable, "-I", "-X", "utf8", TOOL, "--locale", self.locale, *args],
            capture_output=True,
        )
        return result.returncode, result.stdout.decode("utf-8"), result.stderr.decode("utf-8")

    def remove(self, language, msgid):
        path = catalogue(self.locale, language)
        data = read(path)
        start, end = block_of(data, msgid)
        write(path, data[:start] + data[end:])
        return data[start:end]

    def snapshot(self):
        """Every file of the folder, so that a catalogue written or created by mistake shows."""
        return {name: read(os.path.join(self.locale, name)) for name in sorted(os.listdir(self.locale))}

    def add_filled_to_template(self):
        path = os.path.join(self.locale, TEMPLATE)
        write(path, read(path) + f'\nmsgid "{FILLED}"\nmsgstr ""\n'.encode())

    def test_nothing_is_missing_in_complete_catalogues(self):
        code, out, _ = self.run_tool("missing")
        self.assertEqual(code, 0, out)
        self.assertNotIn(SAMPLE, out)

    def test_missing_names_the_catalogue_and_the_msgid(self):
        self.remove(LANGUAGES[0], SAMPLE)
        code, out, _ = self.run_tool("missing")
        self.assertEqual(code, 1)
        self.assertEqual(out.strip(), f"{LANGUAGES[0]}\t{SAMPLE}")

    def test_show_gives_a_string_in_every_language(self):
        expected = {
            language: translation(read(catalogue(self.locale, language)), SAMPLE)
            for language in LANGUAGES
        }
        code, out, _ = self.run_tool("show", SAMPLE)
        self.assertEqual(code, 0, out)
        for language, text in expected.items():
            self.assertIn(f"{language}: {text}", out)

    def test_sort_follows_the_template_and_keeps_every_entry(self):
        before = {language: read(catalogue(self.locale, language)) for language in LANGUAGES}
        code, out, err = self.run_tool("sort")
        self.assertEqual(code, 0, out + err)
        template = read(os.path.join(self.locale, TEMPLATE)).decode()
        order = msgids(template)
        for language, data in before.items():
            after = read(catalogue(self.locale, language))
            # Every line kept; only a blank line may come back where one was missing.
            self.assertEqual(lines(after), lines(data))
            self.assertEqual(msgids(after.decode()), order)

    def test_add_puts_the_entries_back_in_template_order(self):
        self.run_tool("sort")
        before = self.snapshot()
        entry = {"msgid": SAMPLE}
        for language in LANGUAGES:
            entry[language] = translation(before[f"{language}.po"], SAMPLE)
            self.remove(language, SAMPLE)
        code, out, err = self.run_tool("add", self.json([entry]))
        self.assertEqual(code, 0, out + err)
        self.assertEqual(self.snapshot(), before)

    def test_add_keeps_crlf_line_endings(self):
        self.run_tool("sort")
        path = catalogue(self.locale, LANGUAGES[0])
        crlf = read(path).replace(b"\n", b"\r\n")
        write(path, crlf)
        entry = {"msgid": SAMPLE}
        for language in LANGUAGES:
            entry[language] = translation(read(catalogue(self.locale, language)).replace(b"\r\n", b"\n"), SAMPLE)
        for language in LANGUAGES:
            path = catalogue(self.locale, language)
            data = read(path)
            sep = b"\r\n" if b"\r\n" in data else b"\n"
            lf = data.replace(b"\r\n", b"\n")
            start, end = block_of(lf, SAMPLE)
            write(path, (lf[:start] + lf[end:]).replace(b"\n", sep))
        code, out, err = self.run_tool("add", self.json([entry]))
        self.assertEqual(code, 0, out + err)
        self.assertEqual(read(catalogue(self.locale, LANGUAGES[0])), crlf)

    def test_add_refuses_a_msgid_already_present_and_writes_nothing(self):
        before = self.snapshot()
        entry = {"msgid": SAMPLE, **{language: "x" for language in LANGUAGES}}
        code, out, err = self.run_tool("add", self.json([entry]))
        self.assertNotEqual(code, 0)
        self.assertIn("already", err)
        self.assertEqual(self.snapshot(), before)

    def test_add_refuses_a_missing_language_and_writes_nothing(self):
        for language in LANGUAGES:
            self.remove(language, SAMPLE)
        before = self.snapshot()
        entry = {"msgid": SAMPLE, **{language: "x" for language in LANGUAGES[:-1]}}
        code, out, err = self.run_tool("add", self.json([entry]))
        self.assertNotEqual(code, 0)
        self.assertIn(f"missing language, {LANGUAGES[-1]}", err)
        self.assertEqual(self.snapshot(), before)

    def test_add_refuses_a_msgid_the_template_lacks(self):
        entry = {"msgid": "Not a string of Namplivi", **{language: "x" for language in LANGUAGES}}
        code, out, err = self.run_tool("add", self.json([entry]))
        self.assertNotEqual(code, 0)
        self.assertIn("NAMPLIVI_UPDATE_POT", err)

    def test_check_passes_on_the_catalogues_and_finds_a_lexicon_breach(self):
        code, out, err = self.run_tool("check")
        self.assertEqual(code, 0, out + err)
        path = catalogue(self.locale, LANGUAGES[0])
        data = read(path)
        old = translation(data, SAMPLE)
        write(path, data.replace(f'msgstr "{old}"'.encode(), b'msgstr "Piste"', 1))
        code, out, _ = self.run_tool("check")
        self.assertEqual(code, 1)
        self.assertIn(LANGUAGES[0], out)
        self.assertIn(SAMPLE, out)

    def test_add_refuses_a_translation_that_loses_a_percent_s(self):
        self.add_filled_to_template()
        before = self.snapshot()
        entry = {"msgid": FILLED, **{language: "x %s" for language in LANGUAGES}, LANGUAGES[-1]: "x"}
        code, out, err = self.run_tool("add", self.json([entry]))
        self.assertNotEqual(code, 0)
        self.assertIn(f"%s differs in {LANGUAGES[-1]}", err)
        self.assertEqual(self.snapshot(), before)

    def test_check_finds_a_percent_s_lost(self):
        self.add_filled_to_template()
        path = catalogue(self.locale, LANGUAGES[0])
        write(path, read(path) + f'\nmsgid "{FILLED}"\nmsgstr "Mise à jour"\n'.encode())
        code, out, _ = self.run_tool("check")
        self.assertEqual(code, 1)
        self.assertIn(f"{LANGUAGES[0]}\tthe number of %s differs", out)

    def test_check_finds_a_msgid_twice(self):
        path = catalogue(self.locale, LANGUAGES[-1])
        data = read(path)
        start, end = block_of(data, SAMPLE)
        write(path, data + b"\n" + data[start:end].rstrip(b"\n") + b"\n")
        code, out, _ = self.run_tool("check")
        self.assertEqual(code, 1)
        self.assertIn(LANGUAGES[-1], out)
        self.assertIn(SAMPLE, out)

    def test_add_language_writes_into_that_catalogue_alone(self):
        language = LANGUAGES[0]
        # Another language's catalogue, which the command must leave as it is.
        other = os.path.join(self.locale, "zz.po")
        shutil.copy(catalogue(self.locale, language), other)
        self.run_tool("sort")
        before = self.snapshot()
        batch = []
        for msgid in (SAMPLE, PLACEHOLDER, MNEMONIC):
            batch.append({"msgid": msgid, language: translation(before[f"{language}.po"], msgid)})
            self.remove(language, msgid)
            self.remove("zz", msgid)
        untouched = read(other)
        code, out, err = self.run_tool("add-language", language, self.json(batch))
        self.assertEqual(code, 0, out + err)
        self.assertEqual(read(catalogue(self.locale, language)), before[f"{language}.po"])
        self.assertEqual(read(other), untouched)

    def test_add_language_creates_a_missing_catalogue_from_the_template_header(self):
        language = LANGUAGES[0]
        text = translation(read(catalogue(self.locale, language)), SAMPLE)
        os.remove(catalogue(self.locale, language))
        code, out, err = self.run_tool("add-language", language, self.json([{"msgid": SAMPLE, language: text}]))
        self.assertEqual(code, 0, out + err)
        created = read(catalogue(self.locale, language)).decode()
        self.assertIn(f'"Language: {language}\\n"', created)
        self.assertIn("charset=UTF-8", created)
        code, out, _ = self.run_tool("show", SAMPLE)
        self.assertIn(f"{language}: {text}\n", out)
        code, out, _ = self.run_tool("missing")
        self.assertEqual(code, 1)
        self.assertNotIn(f"{language}\t{SAMPLE}\n", out)

    def test_add_language_refuses_a_faulty_batch_whole(self):
        language = LANGUAGES[0]
        good = {}
        for msgid in (SAMPLE, PLACEHOLDER, MNEMONIC):
            good[msgid] = translation(read(catalogue(self.locale, language)), msgid)
            self.remove(language, msgid)
        before = self.snapshot()
        faults = {
            "the {n} differ": {PLACEHOLDER: "Résultats."},
            "the number of & differs": {MNEMONIC: "Ajouter un bloc…"},
            "lexicon, 'Lane'": {SAMPLE: "Piste"},
        }
        for reason, change in faults.items():
            with self.subTest(reason):
                batch = [{"msgid": m, language: change.get(m, t)} for m, t in good.items()]
                code, out, err = self.run_tool("add-language", language, self.json(batch))
                self.assertEqual(code, 2, out + err)
                self.assertIn(reason, err)
                self.assertEqual(self.snapshot(), before)
        extras = {
            "already in": {"msgid": TRANSLATED, language: translation(before[f"{language}.po"], TRANSLATED)},
            "NAMPLIVI_UPDATE_POT": {"msgid": "Not a string of Namplivi", language: "x"},
        }
        for reason, extra in extras.items():
            with self.subTest(reason):
                batch = [{"msgid": m, language: t} for m, t in good.items()] + [extra]
                code, out, err = self.run_tool("add-language", language, self.json(batch))
                self.assertEqual(code, 2, out + err)
                self.assertIn(reason, err)
                self.assertEqual(self.snapshot(), before)

    def test_add_language_fills_an_untranslated_or_fuzzy_entry_in_place(self):
        language = LANGUAGES[0]
        path = catalogue(self.locale, language)
        before = read(path)
        data = before
        texts = {msgid: translation(before, msgid) for msgid in (SAMPLE, PLACEHOLDER)}
        # SAMPLE without a translation; PLACEHOLDER fuzzy, with a stale translation and the
        # previous msgid that msgmerge keeps.
        changes = {
            SAMPLE: (b"", b'msgstr ""'),
            PLACEHOLDER: (b'#, fuzzy\n#| msgid "Old {0}"\n', b'msgstr "x {0}"'),
        }
        for msgid, (flag, stale) in changes.items():
            start, end = block_of(data, msgid)
            key = b'msgid "' + msgid.encode() + b'"'
            current = b"msgstr " + json.dumps(texts[msgid], ensure_ascii=False).encode()
            entry = data[start:end].replace(key, flag + key).replace(current, stale)
            self.assertNotEqual(entry, data[start:end])
            data = data[:start] + entry + data[end:]
        write(path, data)
        batch = [{"msgid": m, language: t} for m, t in texts.items()]
        code, out, err = self.run_tool("add-language", language, self.json(batch))
        self.assertEqual(code, 0, out + err)
        self.assertEqual(read(path), before)

    def test_add_language_refuses_a_language_the_lexicon_lacks(self):
        before = self.snapshot()
        code, out, err = self.run_tool("add-language", "zz", self.json([{"msgid": SAMPLE, "zz": "x"}]))
        self.assertEqual(code, 2, out + err)
        self.assertIn("no column for zz", err)
        self.assertEqual(self.snapshot(), before)

    def json(self, entries):
        path = os.path.join(self.dir, "new.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(entries, f, ensure_ascii=False)
        return path


if __name__ == "__main__":
    unittest.main()
