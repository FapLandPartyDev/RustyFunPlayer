# Serial

For TCode devices connected by USB cable (OSR2, SR6, SSR1 and other TCode firmware).

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Serial output settings](../images/output-settings-serial.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Serial output settings (classic)](../images/output-settings-serial-classic.png)

</div>
</div>

## Connect

1. Add a **Serial** output ([how](index.md#add-and-connect)).
2. Click **Choose port** and pick the device. Prefer the `/dev/serial/by-id/…` entry: it stays the same across reboots. **Refresh ports** after plugging in.
3. Set this output's [limits](index.md#limits-per-output), then connect it.

If you get a permission error, see [Serial device access](../getting-started/install.md#serial-device-access) or open [Doctor](../settings/doctor.md) and click **Allow access now**.

## Device

| Button | What it does |
| --- | --- |
| **Identify** | Ask the device for its name, TCode version and saved ranges. |
| **Use device ranges** | Apply the ranges stored on the device. |
| **Save ranges to device** | Store the current output limits as the device's preferences. |

## Settings

| Setting | What it does |
| --- | --- |
| **Cubic moves (TCode 0.4)** | Smoother reversals on TCode 0.4 firmware. |
| **Baud rate** | Default `115200`. Match your firmware. |
| **Parity, Stop bits, Data bits, Handshake** | Line settings; leave the defaults unless your device needs otherwise. |
| **Enable DTR / RTS** | Control lines. Some boards reset when DTR changes. |
| **Preserve DTR/RTS** | Keep the lines as they are when opening. |
| **Read / Write timeout** | How long to wait for the device. |

A Windows profile's serial settings carry over when you [import it](../settings/index.md#import-a-windows-profile).
