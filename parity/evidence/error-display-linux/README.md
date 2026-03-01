# Native error notifications and details

The General settings page persists the original None, Dialog and Snackbar choices. Malformed files exercise the same error-reporting path as other desktop failures. Snackbar keeps queued arrivals and duplicates in order, leaves a hovered message visible, and gives the pointer two seconds after it leaves. A queued error waits for a visible window after minimization. Show opens selectable details. A second direct error updates the current viewer without leaving a stale dialog behind it. [Maintained X11 test](../../../tools/gui/smoke_error_display_x11.py) · [Pinned upstream queue](https://raw.githubusercontent.com/MaterialDesignInXAML/MaterialDesignInXamlToolkit/v4.7.0/MaterialDesignThemes.Wpf/SnackbarMessageQueue.cs)

The maintained native fixture passed on ELF `a740b69f`. The exact binary also passed the compact workspace and native Xdnd workflows, including real mpv and Serial. [Build hashes](visibility/runtime.sha256) · [Error fixture](visibility/error.txt) · [Compact workspace](visibility/compact.txt) · [mpv and Serial regression](visibility/drop.txt)

[Snackbar](visibility/snackbar.png) · [Hovered queue](visibility/queue-hovered.png) · [Queued error after restore](visibility/after-restoration.png) · [Restored details](visibility/restored-details.png) · [Direct dialog](visibility/dialog.png) · [Suppressed mode](visibility/none.png)

Independent review restored the window after 11 seconds, opened and copied the queued second filename, and closed the details with one dismissal. A new message remained visible for 5.04 seconds. [Independent report](independent-visibility/report.json) · [Receipt](independent-visibility/result.json) · [Selected details](independent-visibility/restored-details-selected.png)

The initial click-through, overlapping dialogs, discarded duplicates, hover expiration and minimized-queue failure remain available for comparison. [Click-through](initial/click-through.txt) · [Initial review](independent-initial/report.json) · [Queue review before the visibility fix](queue-hold/report.json)

Complete General and unrelated modal arbitration, close visual review of all states, Wayland and installed NixOS on this revision remain open.
