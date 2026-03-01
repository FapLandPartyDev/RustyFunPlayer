# Shortcuts and input

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Shortcut settings](../images/settings-shortcuts.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Shortcut settings (classic)](../images/settings-shortcuts-classic.png)

</div>
</div>

A shortcut binds a **gesture** (key, button, axis) to one or more **actions** (play/pause, change an axis limit, switch motion provider, …).

## Add a shortcut

1. **Settings → Shortcut → Add shortcut**.
2. Click **Start capturing** and press the key, button or move the axis.
3. Choose a trigger:

   | Trigger | Fires |
   | --- | --- |
   | Button Press / Release / Click / Hold | On a key or button. |
   | Axis Threshold | When an axis crosses a value. |
   | Axis Drive | Continuously maps an axis to a value. |
   | Axis Offset | Adds axis movement to a value. |

4. Add actions under **Actions** and set their values.

**Copy shortcut** / **Paste shortcut** share shortcuts as text.

## Gesture sources

| Gesture | Notes |
| --- | --- |
| Keyboard | Works while RustyFunPlayer has focus. |
| Mouse button, mouse axis | Focused on Wayland; also in the background on X11. |
| Gamepad | Buttons and sticks. Your desktop session must give you access to controllers. |
| TCode button, TCode axis | Buttons and inputs on a TCode device. |
| Wayland Global | Works while another window has focus. See below. |

## Wayland global shortcuts

1. Capture a key with optional Ctrl, Alt, Shift or Super and choose **Wayland Global**.
2. Click **Apply global shortcuts**. The desktop registers them.
3. KDE Plasma and GNOME 48+ assign the key themselves. On **Hyprland**, click **Copy shortcut ID** and bind it:

   ```lua
   -- hyprland.lua
   hl.bind("CTRL + F9", hl.dsp.global("io.github.faplandpartydev.RustyFunPlayer:key-CTRL-F9"))
   ```

   ```ini
   # hyprland.conf
   bind = CTRL, F9, global, io.github.faplandpartydev.RustyFunPlayer:key-CTRL-F9
   ```

   `hyprctl globalshortcuts` lists the registered IDs.

Needs `xdg-desktop-portal` with a global shortcuts backend (Plasma, GNOME 48+, `xdg-desktop-portal-hyprland`) and the app's desktop entry.

## Input page

| Setting | What it does |
| --- | --- |
| **Mouse zone width / height** | Area a mouse axis gesture maps to. |
| **Wheel zone width / height** | Steps of a mouse wheel axis. |
| **Mouse axis update rate** | How often mouse axes update. |
| **Thumb / Trigger dead zone** | Ignore small gamepad stick and trigger movement. |
| **Enable logging** | Log captured input, to find out what a device sends. |
