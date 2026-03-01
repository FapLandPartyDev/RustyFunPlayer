# Historical DeoVR and HereSphere prototype

The user excluded these integrations on 2026-11-19 before the prototype entered production. These captures describe the isolated test build. The independent reviewer also identified a shared endpoint-control clipping issue after editing the port; that finding remains relevant to the retained sources.

The frozen Linux GPUI app `e4779539` connected to separate TCP fixtures through each compact source card. Both tests edited the endpoint, loaded scripts and chapters, received the exact serial targets `L03200` and `L06799`, disconnected, auto-connected after remote EOF and restored the endpoint after restart. Each peer recorded four connections and four closures. Independent SR6 replay accepted 8,742 DeoVR commands and 8,298 HereSphere commands at the recorded timing. [DeoVR protocol documentation](https://deovr.com/documentation#remote-control)

HereSphere keeps a scene URL with a reported resource. The predecessor reset when a packet had `resource: null` and a valid fallback `path`. The corrected run loaded the fallback, cleared on an explicit blank resource and reloaded the same item after the peer restored it. DeoVR likewise cleared and restored when the peer omitted its media path. Both independent runs used numeric-string telemetry and a one-second observation cadence.

The same app passed the existing remote Windows-path Zoom Player fixture and real mpv and OpenFunscripter through Serial. The first OpenFunscripter harness invocation omitted its runtime environment. The configured retry used the published native app and passed with 10,002 replayed commands.

The toolbar and endpoint rows follow the upstream XAML. The reviewer observed slightly smaller endpoint text and a solid disabled underline. Matched Windows screenshots, actual headset players, installed NixOS for these cards, endpoint shortcut actions and the separate HereSphere script repository remain open.
