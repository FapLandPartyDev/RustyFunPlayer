These SVGs preserve the exact geometries from the unchanged MFP 1.32.1
MaterialDesignThemes 4.7.0 assembly. The
[provenance manifest](provenance.json) records the authenticated DLL hash,
pinned source revision, original enum names/values, geometry hashes and
individual authors. The [independent review](../../parity/reviews/original-icons.md)
compared them with the original DLL's private factory.

The speed-limit help glyph was added to this subset after that review. Its
[additional original DLL observation](../../reference/material-icons-4.7.0/help-original-dll.json)
matches the pinned source path and enum value; Austin Andrews' original author
credit is retained. The earlier subset remains in commit `6b03410`.

The Plugins status dialog adds Wrench, ExclamationBold and Replay. Their
paths from the same unchanged assembly match the pinned source factory.
[Plugin glyph observation](../../reference/material-icons-4.7.0/plugin-original-dll.json)

File output uses Folder and TimerCogOutline from the same original assembly.
The observed paths also match the pinned source factory.
[File output glyph observation](../../reference/material-icons-4.7.0/file-output-original-dll.json)

The Sync Settings controls use FastForward, ClipboardListOutline and
FormatListBulletedSquare from the authenticated original assembly.
[Sync Settings glyph observation](../../reference/material-icons-4.7.0/sync-settings-original-dll.json)

Auto-skip and AB loop use SkipForward, Contain, ContainStart and ContainEnd
from the same assembly. [Media navigation glyph observation](../../reference/material-icons-4.7.0/media-navigation-original-dll.json)

The media path toolbar controls use FileReplaceOutline and LinkPlus. Their
geometry and authorship were recorded with the first-frame icon set.
[Original icon manifest](../../reference/material-icons-4.7.0/selected-manifest.json)

The static-library control uses DatabaseOutline from the pinned 4.7.0
source factory. Colton Wiscombe's artwork attribution is recorded with the
geometry and source checksum. [Static index icon](../../reference/material-icons-4.7.0/static-index-original-source.json)

Internal's Load additional scripts control uses FileMultipleOutline from the
pinned 4.7.0 source factory. [Playlist icon observations](../../reference/material-icons-4.7.0/internal-playlist-original-source.json)

Shortcut Settings uses the pinned gesture-family glyphs for its capture and list rows.
[Shortcut gesture icon observations](../../reference/material-icons-4.7.0/shortcut-gestures-original-source.json)

The conversion adds an SVG wrapper around each original path, preserves its
24×24 viewport and explicitly retains WPF's EvenOdd fill rule. Coordinates,
including Play's fractional offset, are unchanged. Raster parity remains open.
Run `python3 tools/icons/check.py` to verify every shipped SVG against the
reviewed original subset, its registered asset name, author and license notices.
CI runs this check; exporting a new required icon also requires its provenance.

The artwork is Apache-2.0; retain its
[license](../../licenses/MaterialDesign-Icons-Apache-2.0.txt),
[historical licensing policy](../../licenses/MaterialDesign-Icons-policy.txt),
author metadata and the [toolkit MIT notice](../../licenses/MaterialDesignInXaml-MIT.txt).
The metadata snapshot predates the toolkit generator commit and matches every
selected path; it is not claimed as the generator's exact upstream revision.
Upstream application code retains its MIT notice. The native port is AGPL-3.0-or-later.
