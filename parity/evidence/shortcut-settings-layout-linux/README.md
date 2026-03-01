# Shortcut Settings layout on native X11

The 96-DPI Windows reference is the unchanged MFP 1.32.1 release at original source commit `36c08fbb99ac9398a63ff1cca1bbf68cd2228a94`. Both reference client captures are 660×566 including shadows. Their opaque content is the 590×496 crop from (35, 35) through (625, 531). The complete transferred archive has SHA-256 `405b0615d0d2cd2058fcb38c0268276723376e813df2b7fa893890307d7690c6`. [Transfer record](../../../reference/windows-1.32.1/complete-transfer.json)

| Reference state | Archive member under `prior32/captures/` | Client PNG SHA-256 |
| --- | --- | --- |
| Actions tab, no selection | `settings-shortcut/client.png` | `d2e985801b4347974c5ffdd76f8f9c6bdf18e4052f1c83d9b4f3a1a7bf658ac7` |
| Settings tab, no selection | `settings-shortcut-settings/client.png` | `ced7f62808a114dfa40ed262bb81adecc5dcac0139a68200955b20300cba8f08` |

The original groups the capture form at y90–170, the shortcut list at y180–430 and the collapsed Actions/Settings header at y440–476. Capture and Add are the 32-pixel right-hand controls beside the Gesture and Shortcut fields. The original disables the empty selectors and Add. The revised Linux layout uses the same grouping and retains Replace, Copy and Paste in the lower header.

The selected-row layout uses the original 30-pixel card, 8-pixel list inset and 34-pixel gesture badge from XAML. Its colors and icons come from the original gesture converters and pinned toolkit factory. The archive includes action configuration dialog captures and the two empty-page states above. Whole-page raster comparison with a selected binding remains open. [Original shortcut view](../../../reference/upstream/Source/MultiFunPlayer/UI/Controls/Views/ShortcutSettingsView.xaml) · [Original action dialog captures](../../../reference/windows-1.32.1/native-shortcut-controls/README.md) · [Gesture icon provenance](../../../reference/material-icons-4.7.0/shortcut-gestures-original-source.json)

Other visible differences include GPUI’s popup rows, the original list’s always-visible scroll arrows, card shadows and the horizontal capture countdown. Selecting the empty Settings tab also changes the native chevron state. The expanded Linux Actions card retains the resizable split and action enable switches, so its list heights differ from the fixed WPF lists.

## Native verification

X11/Openbox at 96 DPI painted the 600×408 portrait workspace and the 590×496 settings content from worktree commit `be7e406103490d268ed7e8535097942b63af2b86`. The tested ELF SHA-256 is `f433abf4b2940b056b5e6bdb3dc4e0649663d9fe655765a7258fbd4a094a2ac5`. The measured selector underlines are at y125 and y160, compared with y125 and y159 in the reference. [Actions, no selection](actions-no-selection.png) · [Settings, no selection](settings-no-selection.png) · [Selected shortcut and actions](selected-shortcut.png) · [Selected settings](selected-settings.png) · [Measured geometry](geometry.json)

The empty-page probe clicked both disabled selectors and Add and compared the settled capture form and list. The populated probe opened both details tabs, removed the binding and verified its absence after saving. The clipboard smoke round-tripped a shortcut and its actions, preserved action order, disabled state and signed zero, and retained those values across restart. The Serial shortcut smoke captured, added and replaced a binding, exercised the splitter by pointer and keyboard, edited and stepped an action from the unchanged C# sample, and verified dispatch through real mpv and Serial before and after restart.

The nearby pre-change ELF `0a090d9aaed162b1a4f93be1729b545d23d7a75e25ff4742f7f9b38f7ef60069` passed the orientation fixture on display 515 and the compact-window fixture on display 516.

The revised build also passed native keyboard chords and capture, axis-choice action editing with real mpv and Serial, and the orientation/restart fixture with playback active. [Verification log](verification.log)
