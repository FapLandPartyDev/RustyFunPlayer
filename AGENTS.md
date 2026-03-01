# Repository instructions

At the start of every session in this repository, load and use the [Caveman skill](.agents/skills/caveman/SKILL.md). Apply it to chat replies and progress updates by default. Follow the skill's exceptions for clarity and honor explicit requests to switch styles.

Whenever you add or change a setting, verify that it can be configured through `programs.rustyfunplayer.settings` in both NixOS and Home Manager.

Write every user-facing text in `crates/rfp-ui` as a Fluent message in `crates/rfp-ui/locales/<language>/*.ftl`, added to every language (currently `en` and `zh-Hans`), and read it with `crate::i18n::tr()`; format shown numbers and dates through `tr()` too.

Whenever you bump the app version, generate concise release notes in [CHANGELOG.md](CHANGELOG.md) and [its Simplified Chinese translation](docs/CHANGELOG.zh-Hans.md), regenerate the Homebrew cask with `python3 tools/macos/cask.py`, and run `bash tools/mutants/changed.sh <previous release>` until it passes.
