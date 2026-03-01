# Funlink

RustyFunPlayer notices running apps, games and devices and offers to connect them in a card.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![A Funlink offer card for FapLand](../images/funlink-offer.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![A Funlink offer card for FapLand (classic)](../images/funlink-offer-classic.png)

</div>
</div>

Cards appear while no source is connected. Apps under **Always connect** are also offered while another source plays, with **Switch**.

The card offers **Connect** (or **Play**, **Switch**), **Not now**, and **Never for this app / game / device**. Tick **Connect next time without asking** to connect automatically from then on.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Funlink settings](../images/settings-funlink.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Funlink settings (classic)](../images/settings-funlink-classic.png)

</div>
</div>

## Offers

| Setting | Offers a card for | Nix key (`funlink.`) |
| --- | --- | --- |
| **Offer to connect running apps** | Everything below, and apps that announce themselves (FapLand, …). Off disables all offers. | `enabled` |
| **Detect running EDI games** | EDI games. | `detect_games` |
| **Detect running OpenFunscripter** | OFS. | `detect_ofs` |
| **Detect mpv with an IPC socket** | An mpv started with `--input-ipc-server`. | `detect_mpv` |
| **Detect plugged-in USB serial devices** | New TCode devices. | `detect_devices` |
| **Detect VLC and MPC with their web interface on** | VLC, MPC-HC, MPC-BE. | `detect_players` |
| **Detect running Intiface Central** | Intiface Central. | `detect_intiface` |
| **Add new services manually** | Shows **Add another** for extra sources of a kind. | `manual_services` |

All detection is on by default.

## IVE

| Setting | Nix key |
| --- | --- |
| **Relay IVE to play every axis** — see [IVE](../sources/ive.md). | `ive.enabled` |

## Announcement

| Setting | Nix key (`funlink.`) |
| --- | --- |
| **Animate the offer card** (default on) | `animate` |
| **Play a sound** (**Test** plays it) | `sound` |
| **Show a desktop notification** | `notify` |

## Always connect / Never ask again

Lists the apps and games you answered. Remove an entry to be asked again. In Nix: `funlink.always_connect` and `funlink.never_ask`, lists of `{ id = "…"; name = "…"; }`.

## Detect while the app is closed

On NixOS or Home Manager, a background service detects EDI games and OFS while RustyFunPlayer is closed and offers to open it:

```nix
programs.rustyfunplayer.gameDetection.service.enable = true;
```

## For app developers

Any app can announce itself to RustyFunPlayer with a small HTTP request, or one call of the Funlink library for TypeScript, Rust, C# or Java. See the [Funlink developer guide](https://faplandpartydev.github.io/funlink/).
