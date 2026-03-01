# What's New

## v0.1.0

- **Linux desktop player** — sync multi-axis funscripts with videos and games, adjust motion per axis, and control playback with shortcuts.
- **Device connections** — send motion over serial TCode, network outputs, Intiface/Buttplug, or The Handy. Route motion from other apps through a virtual TCode serial port, TCode over UDP, TCP, or WebSocket, or an Intiface relay. **Stop all** pauses playback and sends every reachable device its stop command.
- **Media and game integrations** — connect to media players, VR players, and media servers. Launch EDI games and accept connection offers from compatible apps through Funlink, which also offers running VLC, MPC-HC, MPC-BE, and Intiface Central.
- **Linux setup** — configure the app through NixOS or Home Manager, or use the self-updating AppImage. The interface supports English and Simplified Chinese.
- **Funlink on the local network** — turn on **Find apps and devices on the local network** to be offered TCode devices, OFS and Intiface on other computers or Wi-Fi boards, found through DNS-SD and the Funlink beacon. Add addresses on other subnets, search again, and remember answers per device and address. On NixOS, `programs.rustyfunplayer.funlinkLan.openFirewall` opens the ports.
- **TCode network offers** — devices that announce TCode over UDP, TCP or WebSocket get a one-click **Connect** card.
- **Doctor** — shows whether Funlink listens on the local network, how many apps and devices it hears, and what to do when it cannot listen.
- **TCode v0.4 example device** and an SR6 emulator that can announce itself with `--funlink`.
- **Safety notice** — the Information dialog and the documentation home page explain how to set safe limits, how to stop at any time, and that you use the app at your own risk.
