# FapTap script repository

MultiFunPlayer's public changelog describes the FapTap repository in 1.33.0,
a fix for some videos in 1.33.2, and multi-axis scripts in 1.34. RustyFunPlayer
implemented its own integration using those announcements and FapTap's public
site. See [provenance](../PROVENANCE.md#later-features).

## Use

Open **Script repositories**, choose the **FapTap** tab and turn on **Enable
FapTap repository**. Connect the Web source and open a video on
`https://faptap.net/v/<id>` (or `/watch/<id>`, also inside a playlist). The
video's script is loaded and plays on the chosen axis, L0 by default. A
multi-axis funscript fills every axis it names.

Both NixOS and Home Manager support:

```nix
programs.rustyfunplayer.settings.faptap_repository = {
  enabled = true;
  axis = "L0";
};
```

## How a video is matched

FapTap plays some videos through HLS, which Chromium reports as a `blob:`
source, and others through `https://faptap.net/api/stream?s=<token>`, a token
that changes on every request. Neither names the video, so on a FapTap watch
page the Web source reports the page address as the media path. The
repository reads the video id from that address and asks the public API:

1. `GET https://faptap.net/api/videos/<id>` returns the video with
   `data.script.url`, for example `scripts/<script id>.csv`.
2. `HEAD https://faptap.net/v/<id>` visits the watch page, which hands out a
   `track_token` cookie. FapTap answers script requests without it with HTTP
   401.
3. The script is fetched relative to `https://faptap.net/api/assets/`, as the
   site does, with that cookie. No sign-in is needed.

Some scripts fail on FapTap's own server with HTTP 500, also in a browser on
faptap.net; their videos play without a script.

The script is either CSV, one `at,pos` action per line in milliseconds and
percent, or a funscript. Both pass the same reader as local scripts. The script
appears in the script menu as `<id> - <title>.funscript`.

FapTap pages autoplay small banner and preview videos beside the player and
keep them playing while it loads or is paused. The Web source therefore follows
the largest visible video, preferring a playing one among videos of equal size,
and reports no media until that video can play.
