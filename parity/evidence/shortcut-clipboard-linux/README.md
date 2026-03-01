# Native shortcut and action clipboard

The shortcut editor can copy a whole binding or its assigned actions and paste either into the corresponding part of the editor. The portable clipboard uses the application's existing JSON settings shapes. Unknown action names, action order, disabled states and signed zero survive export, import and restart.

The maintained test used the native X11 clipboard to duplicate a binding and append its action list. An independent external X11 selection client exported both payloads and offered nine imports. Both valid imports persisted. Seven invalid payloads caused no partial changes, including an action array with one valid entry followed by a malformed entry and a number outside the finite `f64` range. The saved settings had the same SHA256 before and after reopening the application. [Independent selection receipt](reviewed/receipt.json) · [Exported binding](reviewed/X11-copied-binding.json) · [Exported actions](reviewed/X11-copied-actions.json)

The independent review accepted the compact 590 × 496 Settings editor with four clipboard buttons. The action search field gives up about 56 pixels to the two action buttons. The Copy buttons use the app's existing transfer icon, with tooltips and accessible labels. [Binding view](reviewed/reopened-binding.png) · [Action view after external paste](reviewed/after-external-paste.png)

The independently reviewed candidate executable had SHA256 `28dce1de405cd453c9cb15486cb8c9c8439d6d68bce4bf2a5d7a102c4553758b`. The unchanged saved-settings digest across restart was `8b3941cc0ffeed3e596790c23f5aa89dc609b3c81e27f5c77179e96be38576b0`. Interchange with the private final version's clipboard format and installed NixOS and Wayland clipboard runs remain open.

The integrated executable `46e1a95a4bcb027e81135c91b37399e85938b2159cd3afbf3af88ca61c1d00da` passed the maintained clipboard test and the real mpv media shortcut regression. The pinned SR6 emulator accepted all 9,792 recorded Serial commands. Rustfmt, strict Clippy, Ruff, nixfmt, actionlint and oracle integrity checks passed.
