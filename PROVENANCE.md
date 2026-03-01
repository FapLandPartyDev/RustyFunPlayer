# Provenance

This file records where the code, behavior and assets of RustyFunPlayer come from.

RustyFunPlayer is an independent, unofficial port of MultiFunPlayer. It is not affiliated with, endorsed by or supported by Yoooi, the author of MultiFunPlayer. "MultiFunPlayer" names the original application and is used here only to describe what this port is compatible with.

AI tools were used extensively during development. Where the port follows public MultiFunPlayer behavior, the project uses comparisons against the pinned 1.32.1 reference to test that behavior.

## Public baseline

The port is based on MultiFunPlayer **1.32.1**, the last public release, published under the MIT license by Yoooi.

- Repository: <https://github.com/Yoooi0/MultiFunPlayer>
- Commit: `36c08fbb99ac9398a63ff1cca1bbf68cd2228a94`
- License: [MIT, copyright 2020 Yoooi](licenses/MultiFunPlayer-Upstream-MIT.txt)

An untouched copy of that source is kept under [`reference/upstream`](reference/upstream/PROVENANCE.md). The copy serves as the behavioral and UI test oracle and is not shipped as part of the application. Rust code that follows a specific upstream algorithm says so in a comment that names the original file and its license. The [Windows reference captures](reference/windows-1.32.1/native-initial/README.md) were recorded from the unchanged public 1.32.1 release.

## Later features

Versions 1.33.0 through 1.34.6 of MultiFunPlayer are distributed only to Patreon supporters. Their source code is not public.

RustyFunPlayer implements selected features from those releases using public information. The project obtained no private upstream source and did not inspect paid binaries. The implementation draws on these public sources.

- the author's public release announcements for [1.33.0–1.33.10](https://www.patreon.com/yoooi/posts/multifunplayer-122740969) and [1.34.0–1.34.6](https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601), and the [public release index](https://www.patreon.com/yoooi/sitemap?l=es-ES)
- the author's public [plugin API examples](https://gist.github.com/Yoooi0/a5976f75574e09cc683aec01a1df804c)
- public issues on the original GitHub repository
- public documentation of the third-party players, servers, devices and protocols involved

Screenshots in those public posts served only as a visual reference. No image was copied from them. Where the public descriptions leave behavior open, the port makes its own choice, and the evidence records it as an implementation choice instead of a match with the original. The [Patreon checklist](docs/PATREON-CHECKLIST.md) lists each feature and its public source.

Reviewers used temporary copies and test builds of RustyFunPlayer, sometimes called “private” in archived test records. The public 1.32.1 source is the baseline for behavior comparisons.

## Assets

The application icon is derived from the MIT-licensed original icon. The changes are described in [`assets/README.md`](assets/README.md). Other icons, fonts and third-party components keep their own licenses, which are collected in [`licenses`](licenses) and described in the [dependency notes](docs/DEPENDENCIES.md).

## Concerns

If you believe something in this repository infringes your rights, please [open an issue](https://github.com/FapLandPartyDev/RustyFunPlayer/issues) or contact me, and I will address it promptly.
