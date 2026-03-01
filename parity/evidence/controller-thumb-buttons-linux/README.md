# Native Linux controller thumb directions

The controller backend emits the original eight direction names for each thumbstick and keeps a physically held button in the next chord. The shortcut editor uses the original user, button and axis labels. Linux digital directions currently activate after half travel on a stick component. The exact Windows driver activation threshold remains unverified.

Both sessions in the NixOS diagnostic emitted Left Thumb Up-Left and Right Thumb Down-Right press and release through typed C# actions. Exact analog samples, two independent repeat streams, and armed Hold cancellation on kernel unplug also passed. The review tested 324 transition cases in debug and optimized builds. Its connected Hold observation occurred earlier than the intended phase in one session, which limits that part of the fixture. [Independent review](report.json) · [Guest log](nixos.log.gz)

The diagnostic used a frozen ELF with the installed Nix dependencies and native plugin helper. It logged missing embedded icons. The run covers the reviewed controller behavior, and installed release and visual acceptance for this revision remain open.
