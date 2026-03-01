# Inputs from other programs

Some programs can only drive a device of their own: a TCode device on a serial port or on the network, or toys through Intiface. RustyFunPlayer can stand in for that device. The program then moves RustyFunPlayer's axes, and RustyFunPlayer plays the motion through its outputs, with each axis's range, inversion and speed limit applied.

The inputs are off by default. Add **Intiface relay** from the source menu to start its server; removing the source stops it. Add **TCode network** to start its UDP and TCP listeners; the TCP port also takes WebSocket connections. Add **Virtual serial / USB** from the source menu to open its port; removing the source closes it. Configure its mode and USB name in the source panel. All of them can also be configured in the profile:

```nix
programs.rustyfunplayer.settings.inputs = {
  virtual_serial.enabled = true;
  intiface_relay = {
    enabled = true;
    port = 12345; # the default, Intiface's own port
    axes = [ "L0" "R0" "V0" ]; # one Intiface device each, in this order; [ "L0" ] by default
  };
  tcode_network = {
    enabled = true;
    udp_port = 8000; # the default for both
    tcp_port = 8000; # TCP and WebSocket
  };
  # Web pages that connect without asking, or are refused without asking.
  web_pages = {
    allowed = [ { id = "https://app.example"; name = "app.example"; } ];
    blocked = [ ];
  };
};
```

The settings work the same way under NixOS and Home Manager.

RustyFunPlayer never sends its own output back into an input, which would make a loop. Its serial outputs neither list nor open the virtual serial port. That covers the pseudo-terminal by its path or by its terminal, and both ends of the USB serial device, whichever RustyFunPlayer created it. Its UDP, TCP, WebSocket and Intiface outputs refuse to connect to a port its own inputs listen on, at `127.0.0.1`, `0.0.0.0` or a name such as `localhost` that leads there, and report why. Other loopback addresses, such as `::1`, never reach the inputs and stay allowed. The reverse order is covered too: an input started on a port an output already sends to ignores that output. The relay answers it with an error at the handshake, the TCP input closes its connection, before any WebSocket handshake, and the UDP input drops its datagrams.

While a program sends motion to an axis, that motion takes precedence over the axis's script and motion provider. When the motion stops, a script or provider takes over again, and an axis with neither stays where the motion left it. Motion for an axis the player does not have is ignored.

## Virtual serial port

On Linux, RustyFunPlayer opens a pseudo-terminal that behaves like a TCode device at 115200 baud. Programs open it at `$XDG_RUNTIME_DIR/rustyfunplayer/tcode`, which is usually `/run/user/1000/rustyfunplayer/tcode`. Set `virtual_serial.path` to use another path.

The port reads commands as Tempest TCode firmware does:

- A command ends at a space, a return or a newline. A return or newline starts the moves of its line together.
- Positions are fractions with up to four digits, so `L05` and `L05000` are both the middle.
- `I` gives a move's duration in milliseconds. `S` gives a speed in units of the four-digit range per 100 ms.
- Easing and gradient suffixes are accepted, and those moves play as linear moves.
- `D0` answers `RustyFunPlayer`, `D1` answers `TCode v0.3`, and `D2` lists the player's axes. `DSTOP` holds the position axes where they are, silences vibration axes and answers `STOP`.

Programs that let you type a port path can use the path directly. In Wine or Proton, link a COM port to it, for example `ln -s $XDG_RUNTIME_DIR/rustyfunplayer/tcode ~/.wine/dosdevices/com5`.

Programs built on Node's `serialport` package, such as FunSync Player, only offer the ports that `udevadm info -e` lists. For these, RustyFunPlayer writes an `udevadm` to `$XDG_RUNTIME_DIR/rustyfunplayer/bin` that adds the virtual port to the real list. Start the program with that directory first on its `PATH`:

```sh
PATH="$XDG_RUNTIME_DIR/rustyfunplayer/bin:$PATH" FunSync-Player.AppImage
```

The port then shows up as `…/rustyfunplayer/tcode — RustyFunPlayer`. Alternatively, list the port as a real USB serial device, described next.

Only one RustyFunPlayer can hold a given path. If RustyFunPlayer ends without closing the port, a watcher removes the path. A path left behind anyway is replaced at the next start, so a program never reconnects to an unrelated terminal. A program that opened the port in exclusive mode, as Node's `serialport` does, can open it again within a second of closing it.

### As a USB serial device

Select USB mode in the source panel, or set `virtual_serial.mode = "usb_gadget"`. The kernel emulates a USB serial adapter made by RustyFunPlayer. Programs open its host end, `/dev/ttyACM*`, which every program that scans for serial ports finds. RustyFunPlayer reads the other end, `/dev/ttyGS*`. No `PATH` change is needed.

Creating the device needs root once per boot. If the device is missing, RustyFunPlayer asks for an administrator password through polkit. It then loads `dummy_hcd`, which emulates a USB controller, and adds a serial gadget through configfs, or the `g_serial` module where configfs has no serial function. It also grants your user access to both ends. If this fails, the port falls back to the pseudo-terminal path and reports why.

The kernel must provide `dummy_hcd` and a serial gadget. The kernels of NixOS, Arch, Debian and Fedora provide them. Ubuntu's kernel has no `dummy_hcd`, so there the port stays a pseudo-terminal.

On NixOS, the system module creates the device at boot, and the user of the active desktop session may open it without a password:

```nix
programs.rustyfunplayer = {
  usbSerialGadget = true;
  settings.inputs.virtual_serial = { enabled = true; mode = "usb_gadget"; };
};
```

The device lasts until the next boot. To remove it earlier, as root:

```sh
g=/sys/kernel/config/usb_gadget/rustyfunplayer
[ -d "$g" ] && { echo > $g/UDC; rm $g/configs/c.1/acm.rfp; rmdir $g/configs/c.1 $g/functions/acm.rfp $g/strings/0x409 $g; }
modprobe -r g_serial 2>/dev/null; modprobe -r usb_f_acm libcomposite dummy_hcd
```

## TCode network

The TCode network input listens on `127.0.0.1` for programs that drive a network TCode device, such as an OSR or SR6 over Wi-Fi. UDP and TCP both listen on port 8000 by default. The TCP port also takes WebSocket connections, so a program that drives a WebSocket device connects to `ws://127.0.0.1:8000/` with any path, such as `/ws`. Change **UDP port** or **TCP and WebSocket port** in the source panel, then press Enter or leave the field to restart both listeners. If one port is taken, the other protocol still starts and the error names the taken port.

Commands are read as on the virtual serial port, with the same answers to `D0`, `D1`, `D2` and `DSTOP`. Over TCP, a command may span several writes, and answers go back on the connection. Over UDP, each datagram holds whole lines, so a datagram that ends without a newline ends its line anyway, and answers go back to the sender. Over WebSocket, each text or binary message holds whole lines in the same way, and answers go back as a text message. A connection that starts with `GET ` is a WebSocket; no TCode command starts that way. Only the loopback interface listens, so programs on other machines cannot reach it.

When a TCP or WebSocket program disconnects, the axes it moved stop: positions hold where they are and vibrations fall silent, so a long move does not outlast the program. Axes another program of the same listener moved since keep their motion. UDP has no connection, and the virtual serial port cannot tell when a program closes it, so the axes their programs moved stop only when the input stops. Programs, pages served from this computer and browser extensions connect over WebSocket without asking. A browser lets any web page open a WebSocket to a loopback port, so the first time a page elsewhere connects, a card asks whether **example.com wants to control your devices**. **Allow** lets it in now and later, **Block this site** refuses it now and later, and **Not now** refuses it until RustyFunPlayer restarts. The page waits up to two minutes for an answer. The Intiface relay asks the same way, and one answer covers both. **Allowed web pages** and **Blocked web pages** in either source panel list the answers, and **Remove** forgets one, so the page asks again. Answers given in the app are kept in `rustyfunplayer/allowed-web-pages.json` and `blocked-web-pages.json` beside `settings.json`, over the `web_pages` lists of the profile, as Funlink keeps its answers. A page that names another host, as DNS rebinding does, or hides its origin, as a sandboxed frame does, is refused. A plain HTTP request to the TCP port, such as a web page's `fetch`, is refused too, so its body never plays as TCode.

KoiSync for Koikatsu Sunshine, for example, connects with its UDP transport at `127.0.0.1` and port `8000`:

```ini
[Device]
Transport = 1
Endpoint = 127.0.0.1
Argument = 8000
```

FunSync Player connects with its WebSocket TCode transport when its URL is `ws://127.0.0.1:8000/ws`. XTPlayer connects to `ws://<address>:<port>/ws`, so choose its network device, the WebSocket type, address `127.0.0.1` and port `8000`.

RustyFunPlayer's own UDP output defaults to `tcode.local:8000` and its TCP output to `127.0.0.1:8080`, so neither reaches this input unless pointed at it.

## Intiface relay

The relay is a Buttplug server on `127.0.0.1`, port 12345 by default. Programs that connect to Intiface can connect to the relay instead. Close Intiface Central first, or choose another port, because only one server can listen on a port.

Change **Port** in the Intiface relay source settings, then press Enter or leave the field to restart the relay on that port. Valid ports are 1–65535. Invalid input restores the saved port.

Both NixOS and Home Manager support the same setting:

```nix
programs.rustyfunplayer.settings.inputs.intiface_relay.port = 12346;
```

Each axis in `axes` is one device, named `RustyFunPlayer L0` and so on. `V` axes are vibrators, and every other axis is a linear device. The relay speaks Buttplug protocol versions 1 to 4. It lists devices and answers commands the way Intiface Engine 5 does:

| Protocol | Linear axis | Vibration axis |
| --- | --- | --- |
| 4 | `OutputCmd` with `HwPositionWithDuration` or `Position` | `OutputCmd` with `Vibrate` |
| 3 | `LinearCmd`, or `ScalarCmd` with `Position` | `ScalarCmd` with `Vibrate` |
| 1 and 2 | `LinearCmd` | `VibrateCmd` |

Values have 9999 steps. `StopCmd`, `StopDeviceCmd` and `StopAllDevices` hold linear axes and silence vibration axes. A program that disconnects stops its devices the same way. Sensors, rotation and other outputs are refused with a device error. **Settings → Funlink** shows the programs that are connected.

## Checked with

FunSync Player 0.11.0 was tested through `appimage-run`, with RustyFunPlayer's TCP output feeding the bundled SR6 emulator:

- **Serial:** FunSync listed the virtual port through the `udevadm` wrapper and connected to it. It reconnected after a disconnect. A script that strokes from 0 to 100 every 500 ms reached the emulator as full strokes at that rate.
- **USB serial device:** FunSync's own port scan listed `/dev/ttyACM0 — RustyFunPlayer`, with no `PATH` change, on NixOS through configfs. Playback reached the emulator as full strokes, FunSync reconnected, and switching modes in the app swapped the device live.
- **Intiface relay:** FunSync (protocol version 4) added `RustyFunPlayer L0`, `R0` and `V0` as linear, linear and vibrate. It drove L0 and R0 at the script's rate.


Set the USB device name in the Virtual serial / USB source panel, or with
`programs.rustyfunplayer.settings.inputs.virtual_serial.usb_name = "testname";`
in NixOS or Home Manager. In USB mode, **Apply** replaces the gadget and makes
its host port available at `/dev/testname`. It disconnects clients and asks
for administrator authorization. Linux still assigns a `/dev/ttyACM*` node.
The custom path points to the same USB serial device.

Use up to 64 ASCII letters, digits, dots, underscores or hyphens, starting with
a letter or digit. Names starting with `tty` are reserved. Leave the field blank
to remove the custom path. Apply refuses existing paths it does not own.
NixOS boot creation uses system settings. Home Manager settings apply when the
app opens the device.
