# The media card, media navigation, path modifiers, heatmap, markers and the
# per-axis script menu.

## Media card

# $name (String) - The media file name.
media-current-media = Current media, { $name }
# $name (String) - The script file name.
media-current-script = Current script, { $name }
media-open-location = Open media location
media-details = Media details
media-file-label = File:
media-file = Media file
media-offset-label = Offset:
media-offset = Media offset

## Auto-skip and media loop

media-auto-skip = Auto-skip
media-auto-skip-enabled-label = Enabled:
media-auto-skip-enabled = Auto-skip enabled
media-auto-skip-offset = Auto-skip offset
media-auto-skip-invalid-offset = Enter a finite auto-skip offset
media-loop = Media loop
media-loop-clear = Clear
media-loop-set-start = Set start
media-loop-set-end = Set end
media-loop-repeat-chapter = Repeat chapter

## Media path modifiers

media-path-modifiers = Media path modifiers
media-path-add-modifier = Add media path modifier
media-path-find-replace = Find/Replace
media-path-decode = Decode
media-path-decode-type = Decode type:
media-path-find = Find
media-path-replace = Replace
media-path-match-case = Match case
media-path-regular-expressions = Use regular expressions
media-path-move-up = Move up
media-path-move-down = Move down
media-path-map = Map media path to file
media-path-file-path = File path
media-path-select-file = Select file
# $path (String) - The chosen file.
media-path-file-missing = Media file no longer exists: { $path }
# $path (String) - The chosen file.
media-path-not-text = Media file path cannot be represented as text: { $path }

## Heatmap

media-heatmap-split-axes = Split axes
media-heatmap-hide-empty = Hide empty
media-heatmap-show-range = Show range
media-heatmap-enable-preview = Enable preview
media-heatmap-combine-heat = Combine script heat
media-heatmap-invert = Invert
media-heatmap-quality = Quality
media-heatmap-quality-accessible = Heatmap quality

## Markers

media-marker-bookmark = Bookmark:
media-marker-chapter = Chapter:

## Script menu

media-script = Script
media-script-menu = Script menu
media-script-open-folder = Open folder
media-script-load = Load
media-script-clear = Clear
media-script-reload = Reload
media-script-lock = Lock
media-script-unlock = Unlock
media-script-load-prompt = Load script
# $error (String) - Why the file picker failed.
media-script-picker-failed = Cannot open file picker: { $error }
# $error (String) - The file and why it failed.
media-script-load-failed = Cannot load script { $error }
media-script-load-superseded = A newer script load replaced this one
media-shortcut-script-load-superseded = The shortcut's scripts were replaced before they loaded
# $count (Number) - How many scripts failed.
# $error (String) - The first file and why it failed.
media-scripts-load-failed = Cannot load { $count } scripts. { $error }
media-script-no-keyframes = The file contains no keyframes for one or more target axes
