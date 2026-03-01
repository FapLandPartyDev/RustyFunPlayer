# Media servers

Follow what a Plex, Jellyfin or Emby client plays, on any device.

## Jellyfin and Emby

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Jellyfin source settings](../images/source-settings-jellyfin.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Jellyfin source settings (classic)](../images/source-settings-jellyfin-classic.png)

</div>
</div>

1. In the server's dashboard, create an API key (**Dashboard → API Keys**).
2. Add **Jellyfin** or **Emby**, enter the server endpoint (default `http://127.0.0.1:8096`) and the API key.
3. **Refresh accounts** and pick your account; **Refresh** clients and pick the device that plays, for example your TV or browser.
4. Connect and play.

## Plex

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Plex source settings](../images/source-settings-plex.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Plex source settings (classic)](../images/source-settings-plex-classic.png)

</div>
</div>

1. Get your Plex token ([how to find it](https://support.plex.tv/articles/204059436-finding-an-authentication-token-x-plex-token/)).
2. Add **Plex**, enter the endpoint (default `http://127.0.0.1:32400`) and the token.
3. Select the account and client, then connect.

## Finding scripts

The server reports the file path as it sees it. If your scripts live elsewhere or the server uses another path, use a [local library](../scripts.md#local-libraries) or a **Media path modifier** in the source settings to map the path.

API keys and tokens are stored in your desktop's Secret Service, never in `settings.json`.
