# Application assets

`icon.svg` is the application icon. It is derived from the original
[MultiFunPlayer icon](https://github.com/Yoooi0/MultiFunPlayer/blob/36c08fbb99ac9398a63ff1cca1bbf68cd2228a94/Assets/icon.svg)
by Yoooi, which is available under the [MIT license](../licenses/MultiFunPlayer-Upstream-MIT.txt).
The play triangle and its long shadow keep the original geometry. The disc is
recolored in rust orange and set in a toothed cog with five riveted bosses.

`icon-symbolic.svg` is a single-color variant for panels and notification
areas that recolor symbolic icons.

The website uses copies of `icon.svg` as `website/src/images/icon.svg` and
`website/theme/favicon.svg`, and a 64 pixel render as `website/theme/favicon.png`.
Update them together.

The desktop entry, AppStream metadata and icons use the application ID
`io.github.faplandpartydev.RustyFunPlayer`, which the app also reports as its Wayland
app ID and X11 window class.

`sources/fapland.png` is the icon of
[Fap Land](https://github.com/FapLandPartyDev/FapLand-Party-Edition)
(`build/icon.png`), scaled to 128 pixels. The Source page shows it on the
FapLand source's tile.
