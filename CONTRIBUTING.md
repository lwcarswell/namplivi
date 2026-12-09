# Contributing to Namplivi

You propose a change through an issue or a pull request on this repository. To build and run the
tests, follow [BUILDING.md](BUILDING.md).

## Before writing code

For a large change, first open an issue that says what you want to change and why. A small fix
can come directly as a pull request.

## What happens to a pull request

Each pull request is built and tested automatically. The first pull request from a new contributor
waits for approval before this run starts.

It is then reviewed and added to the repository. You remain the author of the published
commit. The pull request is then closed, not merged, with a comment that names this commit and
says what changed compared with your proposal.

## Before opening a pull request

Make sure the tests, formatting and lint described in [BUILDING.md](BUILDING.md) pass.

## Translations

To report a wrong translation, open an issue with the "Report a translation error" template.

To fix it yourself, edit the `.po` file of your language in `crates/namplivi-core/po/`, then open
a pull request. `python -I -X utf8 scripts/po.py check` checks the catalogs before you send it.

Interface strings are written in English, in `t()` for Rust code and in `tr()` for C++ code. After
you add or change a string, regenerate the template `namplivi-core.pot`. In Git Bash:

```
NAMPLIVI_UPDATE_POT=1 cargo test -p namplivi-core the_template_lists_every_string_of_the_code
```

In PowerShell:

```
$env:NAMPLIVI_UPDATE_POT = 1
cargo test -p namplivi-core the_template_lists_every_string_of_the_code
Remove-Item Env:NAMPLIVI_UPDATE_POT
```

Then `python -I -X utf8 scripts/po.py missing` lists the strings that each language is missing, and
`python -I -X utf8 scripts/po.py add <file.json>` adds them to all catalogs, in the JSON format
described at the top of `scripts/po.py`. `cargo test` fails until every catalog translates
all the strings of the template.

## License

Namplivi is licensed under AGPL-3.0-or-later. A contribution is published under this license. No
signature or transfer of rights is required.
