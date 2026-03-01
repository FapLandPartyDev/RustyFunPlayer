# Dashboard accessibility on native X11

The changes name 18 previously unnamed dashboard buttons, make eight popup triggers actionable through AT-SPI, and name the Information dialog. The popup triggers use the same confirmation path as keyboard activation. Reopening Source membership rebuilds its menu while preserving focus and checked states.

The independent review compared the dashboard to the sealed x86-64 `09fcd1e` Linux build. All 18 control rectangles matched. Actual AT-SPI actions opened, closed and reopened Source membership, opened Speed limit, and opened and dismissed Information. Escape restored the previous focus. Both disabled media buttons remained non-actionable. The final run verified normal application close and registry withdrawal. [Independent review](INDEPENDENT-REVIEW.md) · [Runtime evidence](atspi-ad19a78-review.tar.gz)

The tested candidate was `ad19a78d4d9e0ddd26b5226e566d1fd6f0412308` with executable SHA-256 `105394e3af652e295c415f7d80095b65ca7223ea6d7005d4b2b05fc5473ee991`. Integrated commit `c5452253a0d0505397263f82e219484a797ada9b` has identical application, dependency, asset, and vendor verifier inputs. The locked workspace run passed 366 tests with 16 opt-in tests ignored. Formatting, UI Clippy, and the GPUI vendor integrity check passed. Six native regressions passed for compact layout, source tabs, axis choices, indexed Serial, curve points, and Information. [Build and regression receipts](build-and-regressions.tar.gz) · [Checksums](SHA256SUMS)

This checkpoint covers the tested dashboard controls under X11 at 96 DPI. The separate vendored GPUI unit test is outside the application workspace test run. Other screens, compositor-specific accessibility, and full keyboard and screen-reader traversal remain open.
