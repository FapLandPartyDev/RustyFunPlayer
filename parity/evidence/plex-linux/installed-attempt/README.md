# Installed NixOS Plex retest

The NixOS guest ran the `630355f` package as UID 1000. The account menu opened and displayed `Fixture user`. After the test clicked the menu, the selector still displayed `Account` and Connect remained disabled. The run timed out before establishing a Plex session or producing Serial output. The captures preserve the fixture interaction failure for diagnosis. [Open menu](accounts.png) · [After attempted selection](selected.png) · [Guest failure](guest-failure.txt)

The separately reviewed Linux workflow with the real Plex server remains recorded in the [Plex milestone](../README.md).
