# Stock NixOS shortcut workflows at dd98921

The stock x86-64 NixOS package ran the clipboard and script-load tests as an ordinary guest user. Independent review matched all 1,019 packaged source files and 41 transferred fixtures to `dd98921858329b0e438b9a53af7d0b4bdbc63c76`. The focused guest changed only which subtests ran. Nix registered the successful result after guest cleanup. [Independent report](report.json) · [Complete evidence](stock.tar.gz)

The clipboard test covered copying shortcuts and action lists within the application, rejecting the wrong payload type, and preserving disabled actions, order and the exact signed-zero bits across restart. The four script-load sessions used real mpv and a kernel Serial PTY. The test covered missing, unsupported and empty scripts, locked batch rejection, the initially empty linked axis, and chaining a seek after a successful load. The reviewer verified complete raw bytes and motion limits for all 16,255 frames. An independent SR6 replay accepted 97,530 commands at their recorded timing.

The executable SHA256 is `391bf3b3d3d73a56b806a3cdd99f5fb88145bf7e9fa556e5bd1d4e83d1f2d2e2`. The registered result is `/nix/store/srqr7wkqszfgq36xnk7adw7d6vsdp4s4-vm-test-run-multifunplayer-native`.

Several screenshots captured an earlier paint state. Settled post-load labels and heatmaps, settled clipboard action counts, original clipboard interchange, ARM64 and the full Linux release audit remain open.
