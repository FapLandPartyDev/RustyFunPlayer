# Network

For TCode devices on Wi-Fi or Ethernet, and for programs that read TCode over the network.

Devices that announce themselves with Funlink need no setup: turn on **Settings → Funlink → Find apps and devices on the local network**, and RustyFunPlayer offers **Connect** when the device appears, then adds the matching UDP, TCP or WebSocket output with its address. See [Funlink](../settings/funlink.md#local-network).

## UDP

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![UDP output](../images/output-network-udp.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![UDP output (classic)](../images/output-network-udp-classic.png)

</div>
</div>

Most Wi-Fi TCode firmware (OSR/SR6 ESP32 builds) listens on UDP.

1. Add a **UDP** output ([how](index.md#add-and-connect)).
2. Enter the device's host and port. Default `tcode.local:8000`; use the device's IP if `.local` names do not resolve on your network.
3. Set this output's [limits](index.md#limits-per-output), then connect it.

## TCP

1. Add a **TCP** output ([how](index.md#add-and-connect)).
2. Enter host and port (default `127.0.0.1:8080`).
3. Set this output's [limits](index.md#limits-per-output), then connect it.

## WebSocket

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![WebSocket output](../images/output-websocket.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![WebSocket output (classic)](../images/output-websocket-classic.png)

</div>
</div>

1. Add a **WebSocket** output ([how](index.md#add-and-connect)).
2. Choose `ws` or `wss`, then host, port and path, for example `ws://192.168.1.50:80/ws`.
3. Set this output's [limits](index.md#limits-per-output), then connect it.

## Pipe

Writes TCode to a local named pipe. Enter a pipe name, or an absolute path to a Unix socket.

## Settings

| Setting | What it does |
| --- | --- |
| **Smooth moves (TCode 0.4)** | Ask the device for its TCode version and ease into and out of reversals. Not available for pipes. |
| **Update rate**, **Stop device on pause** | See [common settings](index.md#common-settings). |

> **No loops:** An output that points at one of RustyFunPlayer's own [inputs](../sources/inputs.md) refuses to connect and says why.
