# Device

A device profile lists the axes your hardware has and which script file feeds each one.

## Built-in profiles

| Profile | Precision | Axes |
| --- | --- | --- |
| `TCode-0.3` | 4 digits | L0–L2, R0–R2, V0 Vibrate, V1 Pump, A0 Valve, A1 Suction, A2 Lube |
| `TCode-0.2` | 3 digits | L0–L2, R0–R2, V0 Vibrate, V1 Pump, L3 Suction |
| `TCode-0.4` | 4 digits | As `TCode-0.3`; an example for TCode v0.4 firmware such as the Tempest SR6 sketch. Serial outputs switch to v0.4 with **Cubic moves (TCode 0.4)**. |

Use the profile matching your firmware's TCode version. Built-in profiles cannot be changed; **Clone selected** to customize.

## Edit a profile

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Device settings](../images/settings-device.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Device settings (classic)](../images/settings-device-classic.png)

</div>
</div>

| Control | What it does |
| --- | --- |
| **Selected device** | The active profile. Changing it disconnects outputs. |
| **Add device**, **Clone selected**, **Rename selected**, **Remove selected** | Manage profiles. |
| **Export selected to clipboard** / **Create from clipboard** | Share profiles as text. |
| **Output precision** | Digits per TCode value (1–10). |
| Axis table | **Name** (A0–Z9), **Friendly name**, **Funscript names**, **Default value**, **Enable axis**. |

**Funscript names** decide which file feeds an axis: `<video>.<name>.funscript`. `*` matches files without a suffix. Names are tried left to right. Example: L0 has `* stroke L0 up`, so both `Movie.funscript` and `Movie.stroke.funscript` play on L0.

Disable axes your device does not have; outputs then do not send them.
