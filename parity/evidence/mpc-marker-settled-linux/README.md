# Settled MPC and marker states

The strengthened fixtures passed on the exact `1b19db1` package and locally hosted Linux X11. The tested executable had SHA256 `0090e1b7f03250bd6a972deecacaa827551a60dc3fa7c5c105220236b94c6fe4`. The earlier installed captures remain archived separately. [Installed review](../installed-stock-1b19db1/REVIEW.md)

- The MPC fixture retained a reported clock of 21 seconds across close and media replacement. The replacement script gives different values at zero and 21 seconds. Serial reached the exact target at 21 seconds, and the painted timeline showed the matching cursor, replacement chapter and script name. [Reopened MPC capture](mpc-reopened.png)
- The marker fixture waited for the typed chapter name to paint and for the final three-second bookmark cursor to appear. The eight exact mpv seeks still passed. [Chapter editor](chapter-name.png) · [Bookmark cursor](marker-seek.png)
- Every captured frame contained six bounded TCode commands and matched the corresponding raw capture. The pinned SR6 emulator replayed 8,388 commands at their recorded timing. [Wire audit](wire-audit.json) · [MPC replay](mpc-sr6.txt) · [Marker replay](marker-sr6.txt)

The stronger fixtures have yet to run inside the NixOS guest. A real MPC-HC/BE peer and comparison against settled Windows reference states remain open.
