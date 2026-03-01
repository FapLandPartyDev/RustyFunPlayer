# Scripts and libraries

## How scripts are matched

When a video starts, RustyFunPlayer looks for funscripts with the video's name. The suffix picks the axis:

| File | Axis |
| --- | --- |
| `Movie.funscript` | L0 Up/Down (stroke) |
| `Movie.surge.funscript` | L1 Forward/Backward |
| `Movie.sway.funscript` | L2 Left/Right |
| `Movie.twist.funscript` | R0 Twist |
| `Movie.roll.funscript` | R1 Roll |
| `Movie.pitch.funscript` | R2 Pitch |
| `Movie.vib.funscript` | V0 Vibrate |
| `Movie.pump.funscript` | V1 Pump |

A multi-axis funscript fills every axis it contains. `.csv` scripts (`at,pos` per line) work too. Change the suffixes per axis in [Settings → Device](settings/device.md).

## Load a script by hand

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

Open the dropdown under the axis name on its mixer strip (it shows the script name or **No script**).

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

Select the axis tab and click the page icon, first in the axis toolbar (**Script menu**). **Clear** is also the **×** on the file row behind the chevron at the right.

</div>
</div>


| Action | What it does |
| --- | --- |
| **Load** | Pick a file for this axis. |
| **Clear** | Remove the script. |
| **Reload** | Read the file again after editing. |
| **Lock** | Keep this script when the media changes. |
| **Open folder** | Show the script's folder. |

## Script repositories

Open **Script repositories** with the second icon of the media toolbar (a database with a magnifier, right of the folder icon). Each repository is a tab: **Local**, **Stash**, **XBVR**, **FapTap**. Enable the ones you use.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Script repositories](images/script-repositories.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Script repositories (classic)](images/script-repositories-classic.png)

</div>
</div>

### Local libraries

Search folders for scripts named like the playing video, wherever the video is.

1. **Enable local repository**.
2. **Add folder** and tick **Recurse subdirectories** to include subfolders.
3. For large collections, **Create static index** to make lookups instant. **Rebuild** after adding files, or use **Use live search**.

Grouping options decide how multi-axis files are combined: **Group scripts by their base name**, **Force multi-axis scripts into separate groups**, **Ignore single item groups**.

### Stash and XBVR

Find scripts on a [Stash](https://stashapp.cc) or [XBVR](https://github.com/xbapps/xbvr) server for the playing video.

1. Enable the repository.
2. Enter the server **Endpoint** (and **API key** for Stash).
3. Choose the **Axis** and the match type: **Match to current file**, **Match selected only**, or **Match all, use first**.

### FapTap

Loads the script of a [faptap.net](https://faptap.net) video playing in the [Web source](sources/desktop-players.md#web).

1. Enable the **FapTap** repository and choose the axis (L0 by default).
2. Connect the Web source and open a `faptap.net/v/<id>` page.

No sign-in needed.

## Heatmap

The heatmap shows the intensity of the loaded scripts over time. Right-click it for **Split axes**, **Hide empty** (with Split axes), **Show range**, **Combine script heat**, **Invert** and **Quality**.

## Auto-skip and loops

Both are icons in the media toolbar. **Auto-skip** (⏭) jumps to the first script action when a video starts, minus the offset. **Media loop** (AB) repeats a section: **Set start**, **Set end** or **Repeat chapter**.
