# The Handy

Drives The Handy through its cloud API.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![The Handy output](../images/output-handy.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![The Handy output (classic)](../images/output-handy-classic.png)

</div>
</div>

## Connect

1. On The Handy, connect it to Wi-Fi and note its **connection key** (shown in the Handy app).
2. Add a **The Handy** output ([how](index.md#add-and-connect)) and enter the connection key.
3. Pick the **Source axis**, usually `L0`.
4. Choose a **Mode** (below).
5. Set this output's [limits](index.md#limits-per-output), then connect it.

The key is stored in your desktop's Secret Service. An **Application ID** is optional; leave **Use a custom application ID** off to use the built-in one.

## Modes

| Mode | How it works | Best for |
| --- | --- | --- |
| **HSSP** | Uploads the script to Handy Hosting; The Handy plays it in sync with the video clock. | Videos and EDI games. Smoothest. |
| **HSP** | Streams the script ahead of time. Live inputs, motion providers and smart limits arrive about a second late. Seeking or pausing restarts the stream. | Scripts without upload. |
| **HDSP** | Sends each move as it happens. Stutters on a slow connection to the Handy servers. | Live inputs and motion providers. |

For EDI games in HSSP mode, the scenes of the selected variant are uploaded together, so scenes usually start without waiting. A variant too large for one upload falls back to uploading each scene when it plays, which adds a short delay.

**Requests** shows how many API calls were sent.
