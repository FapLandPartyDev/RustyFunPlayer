# FapLand and ofs-ws-extended

FapLand Party Edition serves the OpenFunscripter WebSocket API at
`ws://127.0.0.1:<port>/ofs`. Add the **FapLand** source and connect it; its
default endpoint is `ws://127.0.0.1:8080/ofs`.

On the same socket, RustyFunPlayer speaks
[ofs-ws-extended](https://github.com/FapLandPartyDev/funlink/blob/main/OFS-WS-EXTENDED.md):
it tells the app which devices it drives and lets the app adjust their travel
ranges. The FapLand and OFS sources both offer the extension, so any app that
implements it can show the devices, and a profile that connects FapLand through
the OFS source keeps working. Apps that do not know the extension keep the
plain OFS behavior, so OpenFunscripter, the Windows MultiFunPlayer and older
FapLand releases work unchanged.

## Handshake

After connecting, RustyFunPlayer sends:

```json
{ "type": "command", "name": "device_hello", "data": { "protocol": 1, "application": "RustyFunPlayer", "version": "0.1.0", "features": ["funscript_append"] } }
```

An app with the extension answers:

```json
{ "type": "event", "name": "device_hello", "data": { "protocol": 1, "application": "FapLand", "version": "0.6.32" } }
```

The source then shows the app, for example `FapLand · FapLand`, or the name
given to the source.

## State

RustyFunPlayer sends `device_state` commands while the extension is active: at
once when an output, axis or playback value changes (checked every 250 ms), and
at least every second so the app can follow the media position.

```json
{
  "type": "command",
  "name": "device_state",
  "data": {
    "outputs": [
      {
        "id": "serial:0",
        "kind": "Serial",
        "detail": "/dev/ttyUSB0",
        "status": "connected",
        "error": null,
        "rate": 60,
        "axes": [{ "axis": "L0", "enabled": true, "minimum": 0.0, "maximum": 1.0 }]
      }
    ],
    "axes": [
      { "axis": "L0", "name": "Up/Down", "script": "F-Land.funscript", "motionProvider": null, "link": null, "syncing": false }
    ],
    "playback": { "media": "round.mp4", "playing": true, "position": 12.3, "duration": 60.0, "speed": 1.0 }
  }
}
```

`status` is one of `connected`, `connecting`, `disconnecting`, `disconnected`
and `failed`. `syncing` is true while an axis blends back to its script after a
seek or media change.

## Live scripts

RustyFunPlayer lists `funscript_append` in its `device_hello` features. An app
that generates motion while it runs can then send only the new actions:

```json
{ "type": "event", "name": "funscript_append", "data": { "name": "live.funscript", "actions": [{ "at": 12500, "pos": 80 }] } }
```

Each event carries 1 to 1000 actions. Entries without a valid `at` (ms, at
least 0) and `pos` (0 to 100), and actions not later than the script's last
one, are ignored. The script is extended in place: the axis keeps its place in
it and neither blends nor restarts, while `funscript_change` still replaces the
script as before. An unknown name starts a script. Past 20000 actions, those
more than 60 s behind the media position are dropped.

## Range edits

The app may move both travel bounds of one output axis. Bounds are fractions
of the full travel; the span must be at least 0.01.

```json
{ "type": "event", "name": "device_set_range", "data": { "output": "serial:0", "axis": "L0", "minimum": 0.1, "maximum": 0.9 } }
```

The change applies like a range slider edit and is reported back in the next
`device_state`.

## Earlier names

FapLand releases from before the specification use FapLand-specific names, and
RustyFunPlayer still accepts them:

- RustyFunPlayer sends the hello twice, as `device_hello` and as the earlier
  `rfp_hello`, with the same data except `features`.
- An app that answers with the earlier `fapland_hello` event gets `rfp_state`
  instead of `device_state`. Once an app answers `device_hello`, even after
  `fapland_hello`, it gets `device_state` for the rest of the session. A
  second answer neither adds a second app nor restarts the state updates.
- Range edits arrive as `device_set_range` or as the earlier
  `fapland_set_range`.

## Discovery

While its RustyFunPlayer bridge runs, FapLand announces it over
[Funlink](FUNLINK.md) as `ofs-ws-fapland`, the alias of `ofs-ws-extended` that
names FapLand, and for older hubs as `ofs-ws` with the feature `fapland-native`,
both with the same endpoint, together with its name, version and icon. Older
releases announce only the `ofs-ws` service. RustyFunPlayer shows one card for
either announcement and
offers to connect it without entering the address, through a FapLand source
already set to that address, or else the first FapLand source if it is not
listed. When the first FapLand source is listed with another address,
accepting adds a FapLand source named after the app for this service. An
always-connect or never-ask answer belongs to the app's announcement ID, so it
keeps applying when FapLand moves from the earlier announcement to the new one.

Another app that announces `ofs-ws-extended`, or a plain `ofs-ws` service
without the feature, is offered to the OFS source. When it also announces
`ofs-ws` with the same endpoint, it still gets one card, for the extended
service.

FapLand keeps a stable announcement ID in its `funlink.id` setting and says
goodbye when the bridge stops. The bridge runs unless it was turned off in
FapLand, so a fresh install is offered too; when port 8080 is busy and no port
was chosen, it uses any free port. To play FapLand's rounds on your device
through RustyFunPlayer, also choose RustyFunPlayer as the device in FapLand.
The bridge listens on 127.0.0.1 only, but unlike the Funlink hub it does not
check which local user connects.
