# Interface and theme

In the mixer layout these settings are on the **Appearance** page; in the classic layout on **Interface** and **Theme**.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Settings → Appearance](../images/settings-appearance.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Settings → Interface (classic)](../images/settings-interface-classic.png)

![Settings → Theme (classic)](../images/settings-theme-classic.png)

</div>
</div>

## Interface

| Setting | What it does | Nix key |
| --- | --- | --- |
| **Style** | **Mixer** (default) or **Classic**, the original MultiFunPlayer layout. Same features. | `interface.style` = `"modern"`, `"classic"` |
| **Tray icon** | Tray icon with a mixer popover. | `interface.tray` |

## Mixer colors and font

In the classic layout these are on the **Interface** page and color the tray popover; the classic window uses the [Theme](#classic-theme) page.

The mixer follows Material 3: one **Seed color** generates every color.

| Setting | What it does | Nix key |
| --- | --- | --- |
| **Seed color** | Base color, `#rrggbb`. | `interface.modern.seed` |
| **Dark theme** | Dark or light scheme. | `interface.modern.dark` |
| **Font** | Installed font family; empty uses bundled Roboto. Applies when you leave the field. | `interface.modern.font` |
| **Advanced colors** | Override single roles such as `primary` or `surface`. Empty uses the generated color. **Reset colors** clears all. | `interface.modern.colors.<role>` |

A base16 palette works too: `interface.modern.base16 = { base00 = "…"; … base0F = "…"; }`.

### Stylix

With [Stylix](https://github.com/danth/stylix) enabled, the Nix modules color the mixer and tray with your Stylix palette and font. The app then shows which tool supplies the colors and disables those controls. Opt out with `programs.rustyfunplayer.stylix.enable = false;`.

## Classic theme

The **Theme** page colors the classic layout: hue, saturation and brightness picker, **Dark mode**, **Color adjustments** and **Contrast**.
