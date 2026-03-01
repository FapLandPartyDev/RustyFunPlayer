## The card and the notification that offer an app or game Funlink found.

# $name (String) - The app or game that announced itself.
funlink-available = { $name } is available
# $name (String) - The app or game that announced itself.
# $detail (String) - What it runs and what accepting does.
funlink-notification-body = { $name } { $detail }
# Follows the app or game's name on the card.
funlink-running-edi = is running with EDI support.
# $version (String) - The version the app announced.
funlink-running-version = { $version } is running.
funlink-running = is running.
# Follows a USB device's name on the card.
funlink-plugged-in = is plugged in.
# Follows the name of an app on the local network on the card.
# $address (String) - The address it announced from.
funlink-running-at = is running at { $address }.
# $version (String) - The version the app announced.
# $address (String) - The address it announced from.
funlink-running-version-at = { $version } is running at { $address }.
# Follows the name of a device on the local network on the card.
# $address (String) - The address it announced from.
funlink-device-at = is on the network at { $address }.
# $source (String) - The source that plays now.
funlink-ask-switch = Switch from { $source }?
funlink-ask-play = Play it with RustyFunPlayer?
funlink-ask-connect = Connect to follow its playback?
funlink-ask-device = Play on it as a TCode device?
funlink-ask-device-server = Play on its devices?
# $running (String) - What runs, such as "is running.".
# $question (String) - What accepting does, as a question.
funlink-offer-detail = { $running } { $question }
funlink-switch = Switch
funlink-not-now = Not now
funlink-never-game = Never for this game
funlink-never-app = Never for this app
funlink-never-device = Never for this device
funlink-still-connecting = RustyFunPlayer is still connecting a source. Try again in a moment.
# $name (String) - The app whose icon could not be saved.
# $error (String) - Why it could not be saved.
funlink-icon-failed = Cannot keep the icon of { $name }: { $error }

input-usb-name = Custom /dev path. For example, testname opens at /dev/testname. Start with an ASCII letter or digit. Use up to 64 letters, digits, dots, underscores, or hyphens. Leave blank for the kernel’s default path. Apply in USB mode disconnects clients.
input-usb-name-invalid = Enter a device basename using the allowed characters. Names beginning with tty are reserved.
input-usb-apply = Apply
