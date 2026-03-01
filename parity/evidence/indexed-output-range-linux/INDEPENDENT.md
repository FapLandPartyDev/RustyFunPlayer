# Independent indexed output range Set shortcut review

**Scoped pass on ELF `375527e52b4e98d8a366be08426de9fe3b77e734a58c942592fd35535b340226`.** The executable and launcher hashes verified. I reconstructed all nine pinned changed source files from base `7f6175a` and the frozen patch. The review covers minimum and maximum Set shortcuts and their native editor.

Public 1.32.1 specifies the target's indexed `Axis::Range::Minimum::Set` and `Maximum::Set` names, `Target axis` and `Value` labels, an unselected axis and `0%` default value, whole-percent display with one-percentage-point steppers, and an input domain from 0 to 100%. The setting builder uses the type default when a default is absent. The action changes only the requested bound and clamps it at least one percentage point from the opposite bound. The native registry, numeric editor and worker-setting write follow those rules. Slider painting is updated separately and does not emit an extra change that could re-quantize the worker's setting.

On the exact native build at 96 DPI on display `:468`, I added both UDP/1 actions through the native Settings catalog. Both controls exposed the original labels and default. I selected L0, entered `41%` and `65%`, then invoked them from native Serial button input. Two loopback kernel UDP receivers recorded separate motion from real paused mpv and the loaded script.

| Stage | UDP/0 exact L0 low and high | UDP/1 exact L0 low and high |
|---|---|---|
| Initial range | 3200 and 6799 | 3500 initially |
| Both editor-created shortcuts applied | 3200 and 6799 | 4580 and 6019 |
| Too-low maximum constrained to 42% with minimum at 41% | 3200 and 6799 | 4120 and 4180 |
| Maximum restored to 65% and process restarted | 3200 and 6799 | 4580 and 6019 |

The unavailable V9 target left the clamped motion unchanged and a later action in the same group still ran. Source UDP socket identities stayed fixed for both outputs during edits. The normal restart retained index-one range 41%–65%, index-zero range 20%–80%, and both typed action records without needing to invoke them to restore the range. The audit scanned 445 and 446 UDP frames and confirmed the expected encoded values. The first attempt captured the Maximum dialog during its opening animation and missed the input focus. That diagnostic remains available. The passing run waited on both painted labels before interacting.

Middle, Size, Offset and Drive, Buttplug and Handy ranges, matched Windows screenshots, installed NixOS and physical peripherals fall outside this evidence.
