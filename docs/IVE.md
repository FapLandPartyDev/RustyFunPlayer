# IVE bridge

[IVE](https://iveplay.io) syncs funscripts to videos on many sites. Its
browser extension follows the page's video, and the IVE Companion app reads
the page, offers the scripts it finds and drives the devices. IVE plays one
script per video, on the stroke axis. Its EroScripts panel lists a video's
`.twist`, `.roll` and `.pitch` files as separate choices, and whichever one is
picked plays as the stroke.

The bridge lets RustyFunPlayer play what IVE syncs, with every axis and
RustyFunPlayer's own device settings. IVE keeps working as before: its panels,
library, Hub and heatmap are unchanged.

## How it works

The extension always connects to `ws://127.0.0.1:47269`; IVE cannot change
that. The Companion moves to another port, and `rustyfunplayer-detect` takes
47269 and passes every message both ways unchanged. On the way it reads:

- the browser's playback: `play`, `pause`, `seek`, `rate` and `time`,
- the scripts the Companion's panel offers on the page,
- the script the Companion loads, from `scriptLoaded`.

When a script is loaded from a panel, the bridge asks the page for the other
files of the same video, the way the Companion reads pages: it lists the
page's funscript links and fetches each one through the extension, with the
browser's login. A file named `Video.twist.funscript` beside
`Video.funscript` belongs to the same video; any axis name RustyFunPlayer
knows counts, such as `surge`, `sway`, `twist`, `roll`, `pitch`, `vib` or
`R0`. A single file whose `axes` hold other axes is split into them. Picking
any file of a video loads the whole set, so picking the twist file by mistake
still plays the stroke from the main file.

The set is kept in `~/.cache/rustyfunplayer/ive`, so a video replayed later
from IVE's library gets every axis again without the page.

The bridge offers it all as an
[OpenFunscripter WebSocket server](FAPLAND.md) at `ws://127.0.0.1:47278/ofs`.
It sends the video's address as the media path and each script by name, for
example `Video.twist.funscript`, which RustyFunPlayer's IVE source assigns to
the twist axis. Controls sent to it, such as seeking from RustyFunPlayer, do
not reach the browser.
It also sends `script_source` with the URL the Companion loaded the script
from, and while it is connected the IVE source shows where the script came
from, such as **Script from discuss.eroscripts.com**.

A browser lets any web page open a WebSocket to a loopback port, and both
ports tell which video plays. So 47269 lets IVE's extension in without
asking, as the Companion does: IVE's Chrome extensions by their IDs, and
Firefox extensions, which Firefox names by a random ID. 47278 lets in
programs, pages served from this computer and browser extensions. The first
time any other page connects to either, a desktop notification asks whether
**example.com wants to use the IVE bridge**. **Allow** and **Block this site**
are kept with the answers RustyFunPlayer's inputs ask with, in
`allowed-web-pages.json` and `blocked-web-pages.json` beside `settings.json`,
so one answer covers both and **Allowed web pages** and **Blocked web pages**
list it for removal. Closing the notification refuses the page until the
detector restarts. A page that names another host, as DNS rebinding does, or
hides its origin, as a sandboxed frame does, is refused without asking.

While the extension is connected through it, the bridge announces itself over
[Funlink](FUNLINK.md) as **IVE**, an `ofs-ws` service with the feature
`ive-bridge`. RustyFunPlayer plays it in its own **IVE** source, which the
Sources list shows once it is added, and which **Add source** offers like any
other kind. The first time, a card asks whether to connect IVE. **Connect**
remembers the answer, unless **Settings > Funlink > Connect next time without
asking** is off: from then on IVE connects by itself while no source
plays, and while another source plays the card asks to **Switch** to it.
**Settings > Funlink > Always connect** lists IVE for removal. Each time the
browser connects again it is offered again; disconnecting it by hand holds
until then.

## Setup

Install IVE and RustyFunPlayer, connect your devices to RustyFunPlayer's
outputs rather than to the Companion, so only RustyFunPlayer drives them, and
answer **Connect** the first time IVE is offered. Start the IVE Companion as
usual; the detector does not start it, and only restarts one that runs.
**Launch** on the IVE source's tile starts it, as `ive-companion` or the
`io.iveplay.companion` Flatpak. A Flatpak started this way runs with
`--die-with-parent` and closes with RustyFunPlayer. The first time RustyFunPlayer runs while IVE
is installed, the detector:

1. moves the Companion's WebSocket port from 47269 to 47279 in its
   `config.json`. The Companion reads the file only when it starts and fills
   in what the file leaves out, so this works before its first start too.
2. restarts a running Companion, which still holds 47269, the way it was
   started: `flatpak run` for the Flatpak, the same program for the deb, rpm
   or AppImage.
3. takes 47269 and relays it to the Companion.
4. adds `~/.config/autostart/rustyfunplayer-detect.desktop`, which runs
   `rustyfunplayer-detect --while-ive` at login, so IVE keeps working while
   RustyFunPlayer is closed. With a `rustyfunplayer-detect.service` user
   unit, such as the one the [NixOS and Home Manager
   modules](NIXOS.md#connection-offers-and-game-detection) install, the
   service relays instead.

The detector that relays keeps running after RustyFunPlayer closes. It
follows the profile; while RustyFunPlayer runs, the switch in the app decides,
also with a managed profile.

It looks for the Companion's settings in
`~/.var/app/io.iveplay.companion/config/io.iveplay.companion/config.json` for
the Flatpak and `~/.config/io.iveplay.companion/config.json` for the native
packages. It counts IVE as installed when the Flatpak is installed for the
user or the system, when `ive-companion` is in `/usr/bin` or on the `PATH`,
or when one of those settings folders exists, which an AppImage leaves after
its first start.

Turning **Relay IVE to play every axis** off under **Settings > Funlink**, or
`"ive": { "enabled": false }` in the profile, undoes it: the detector moves
the Companion back to 47269, restarts it, removes the login entry and exits.
It moves back only Companions it moved, as noted in
`~/.local/state/rustyfunplayer/ive-companion.json`; a port chosen by hand
stays.

## Settings

| Key | Default | Meaning |
| --- | --- | --- |
| `ive.enabled` | `true` | Runs the bridge in `rustyfunplayer-detect` while IVE is installed. |
| `ive.extension_port` | `47269` | Where the extension connects. |
| `ive.companion_port` | `47279` | Where the bridge moves the Companion. |
| `ive.feed_port` | `47278` | Where the bridge offers its feed. |
| `ive_source.endpoint` | `ws://127.0.0.1:47278/ofs` | Where RustyFunPlayer's IVE source connects. An accepted offer sets it to the announced address. |

`rustyfunplayer-detect` also takes `--ive on|off`, `--ive-extension-port`,
`--ive-companion-port` and `--ive-feed-port`, which replace the profile's
values, and `--while-ive`, which exits once the bridge is off.

## Limits

- The Companion's WebSocket server gives up when its port is taken, and does
  not try again. A Companion that started while the bridge held its port, or
  that still holds 47269, is restarted, at most once a minute. If another
  program holds 47269, the bridge tries again every 5 seconds.
- Uninstalling RustyFunPlayer without turning the relay off first leaves the
  Companion on 47279, out of the extension's reach. Set `wsPort` back to
  47269 in its `config.json`, or delete the key.
- The login entry needs a desktop that runs XDG autostart entries, as GNOME,
  KDE and systemd's `xdg-autostart-generator` do. Elsewhere, run the user
  service or start `rustyfunplayer-detect --while-ive` with the session.
- Sites the Companion does not offer a panel for, and scripts loaded from
  IVE's Hub, get only the script the Companion loaded until the set is known.
- The extension reads only files on the page's own site, up to 32 MiB. Other
  files are downloaded directly, without the browser's login.
- IVE's messages are not documented; the bridge was written against IVE 2.7.3.
