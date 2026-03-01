# VR players

VR players usually run on a standalone headset. Point the source at the headset's IP address on your network.

## DeoVR and HereSphere

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![DeoVR source settings](../images/source-settings-deovr.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![DeoVR source settings (classic)](../images/source-settings-deovr-classic.png)

</div>
</div>

1. In the player, enable **Remote control** (DeoVR: Settings → Remote control; HereSphere: its timestamp server). Default port `23554`.
2. Find the headset's IP address in its Wi-Fi settings.
3. Add **DeoVR** or **HereSphere** and enter `<headset-ip>:23554`.
4. Connect, then play a video in the headset.

Scripts are matched by the video's file name, so keep the scripts in a [local library](../scripts.md#local-libraries) or a [Stash/XBVR](../scripts.md#stash-and-xbvr) server named like the videos.

## Whirligig

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Whirligig source settings](../images/source-settings-whirligig.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Whirligig source settings (classic)](../images/source-settings-whirligig-classic.png)

</div>
</div>

1. In Whirligig, enable its sync server (default port `2000`).
2. Add **Whirligig**, enter `127.0.0.1:2000` or the PC's address, connect.

On a Steam install, **Launch** opens Whirligig through Steam.
