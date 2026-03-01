# Plex account selection on installed NixOS

The native GPUI source started without a selected Plex account. The driver entered a synthetic token, refreshed accounts and selected Fixture user in the compact menu. The test checked duplicate and invalid account filtering, exact Serial motion, read-only controls, then Play, Seek and Pause when the fixture advertised Companion support. Revocation disabled controls again. The app closed normally and a second launch restored the account and masked token through Secret Service. [Account menu](native/accounts.png) · [Selected account](native/selected.png) · [Restored token](native/restored-token.png) · [Companion commands](native/commands.json)

The test ran as UID 1000 against the same installed package as the stored-account milestone. The simulated Plex peer was local to the guest. An earlier attempt reached the GUI but failed during account refresh with an HTTP 400 from the fixture. The focused driver waits for the token field to paint its focus and names failed fixture request checks. [Successful NixOS run](nixos.log.gz) · [Earlier failure](initial-failure/accounts-http400.log) · [Stored-account run](../installed-stored-account/README.md)

The independent reviewer verified that the raw and JSONL captures matched and replayed 67,140 guest commands and 3,522 host commands on the unchanged SR6 emulator at the recorded timing. Both runs reached all six exact targets. [Installed replay](installed-sr6-replay.log) · [Host replay](host-sr6-replay.log)

The unchanged Plex server ran in a separate native host test. Physical hardware, an unchanged Plex server inside the NixOS guest and matched original visuals remain open. [Host server evidence](../README.md)
