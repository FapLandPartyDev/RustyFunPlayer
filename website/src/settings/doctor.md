# Doctor

**Settings → Doctor** checks what your system lets RustyFunPlayer do and tells you how to fix what it blocks. Start here when something does not work.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Doctor](../images/settings-doctor.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Doctor (classic)](../images/settings-doctor-classic.png)

</div>
</div>

Each item shows a state:

| State | Meaning |
| --- | --- |
| **Ready** | Works. |
| **Limited** | Works with limits; read the details. |
| **Setup required** | Follow the steps shown, then press **Refresh**. |
| **Not in use** | Feature is unused; nothing to do. |

## What it checks

| Section | Items |
| --- | --- |
| Current session | Source, output connections, scripts, playback, device configuration, recent errors, debug logging. |
| Devices | Serial port access (with **Allow access now**), gamepads. |
| Games and apps | Game/app/device detection, Funlink ports, Funlink on the local network (ports, apps and devices heard, firewall hint), EDI game port, virtual serial and Intiface inputs. |
| Desktop | Application menu entry (AppImage only, with **Add to menu**), global shortcuts portal, window placement, tray, notifications, D-Bus. |
| Storage | Password storage (Secret Service), settings folder permissions. |

**Open debug log** opens the folder with `application.log`.

## Application menu (AppImage)

An AppImage does not add itself to the application menu. When RustyFunPlayer runs as an AppImage, Doctor looks for a menu entry that starts it, including one made by AppImageLauncher or Gear Lever. If there is none, or the entry starts an AppImage that has since moved, press **Add to menu**. It writes, for your user only:

- `applications/io.github.faplandpartydev.RustyFunPlayer.desktop`, starting this AppImage file;
- `icons/hicolor/scalable/apps/io.github.faplandpartydev.RustyFunPlayer.svg` and `…RustyFunPlayer-symbolic.svg`,

both under `$XDG_DATA_HOME`, by default `~/.local/share`. Doctor spots a moved AppImage through the entry's `TryExec` line; an entry without it that points at an old path must be deleted by hand.

The entry also lets [Wayland global shortcuts](shortcuts.md#wayland-global-shortcuts) remember their keys. Keep the AppImage at a fixed path first; in-app updates replace the file in place, so the entry keeps working. To remove it, delete those files. Packages from NixOS, Home Manager or a distribution bring their own entry, so the check only appears for the AppImage.
