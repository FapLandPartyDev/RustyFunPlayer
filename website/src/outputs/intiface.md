# Intiface / Buttplug

Drives toys supported by [Intiface Central](https://intiface.com/central/): vibrators, strokers, Bluetooth devices and more.

## Connect

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Buttplug.io output](../images/output-buttplug.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Buttplug.io output (classic)](../images/output-buttplug-classic.png)

</div>
</div>

1. Start Intiface Central and press **Start Server**. Put your toy in pairing mode. A running Intiface Central is detected and offered in a card.
2. Add a **Buttplug.io** output ([how](index.md#add-and-connect)). Default endpoint `ws://127.0.0.1:12345`.
3. Set this output's [limits](index.md#limits-per-output), then connect it. It scans on connect; wait for your toy under **Connected devices**. If it does not appear after the scan ends, click **Toggle Scan** once to scan again (clicking it during a scan stops the scan).
4. Map an axis to the toy's actuator (below), then start playback.

## Map axes to devices

Each axis can drive one or more device actuators.

1. Under **Device map**, choose an **Axis** (for example V0 or L0).
2. Pick the **Device**, its **Actuator** (Vibrate, Oscillate, Position, …) and **Index**.
3. Choose the **Update mode**:
   - **FixedUpdate**: send at a fixed rate.
   - **PolledUpdate**: send whenever the device is ready for the next value.

**Clear** removes a mapping.

> **Tip:** To feed a stroke script into a vibrator, map `L0` to the vibrator's Vibrate actuator, or link the V0 axis to L0 in [axis settings](../axes.md#axis-settings).

Bluetooth access is handled by Intiface, so RustyFunPlayer needs no extra permissions.
