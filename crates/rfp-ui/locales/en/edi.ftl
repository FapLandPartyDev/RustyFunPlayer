# The EDI source: its game library, launch settings and status line.

edi-no-game = Add a game to the EDI library first
edi-remove-active = Disconnect EDI before removing the game it plays
edi-add-prompt = Add EDI game
edi-script-prompt = Choose launch script
edi-options-placeholder = Launch options
edi-command-placeholder = Command, e.g. bash /path/launch.sh

## Game list

# $count (Number) - How many scenes the gallery has.
# $launcher (String) - How the game starts, such as Steam.
edi-game-detail =
    { $count ->
        [one] { $count } scene · { $launcher }
       *[other] { $count } scenes · { $launcher }
    }
# $count (Number) - How many scenes the gallery has.
# $launcher (String) - How the game starts, such as Steam.
# $variant (String) - The device variant the gallery plays.
edi-game-detail-variant =
    { $count ->
        [one] { $count } scene · { $launcher } · { $variant }
       *[other] { $count } scenes · { $launcher } · { $variant }
    }
edi-no-executable = No executable
edi-launch = Launch game
edi-game-settings = Game settings
edi-remove = Remove from library
edi-looking = Looking for the EDI gallery…
edi-drop = Drop a game folder here
edi-games = Games
edi-port-label = Port:
edi-port = EDI port

## Status line, whose parts are joined with " · "

# $port (String) - The port EDI listens on.
edi-status-listening = Listening on localhost:{ $port }
# $scene (String) - The scene name.
# $kind (String) - The kind of scene.
edi-status-scene-kind = { $scene } ({ $kind })
# $scene (String) - The scene, with its kind.
edi-status-paused = Paused { $scene }
# $scene (String) - The scene, with its kind.
edi-status-playing = Playing { $scene }
# $scene (String) - The scene, with its kind.
edi-status-finished = Finished { $scene }
edi-status-waiting = waiting for the game
# $intensity (String) - The intensity, formatted as a percentage.
edi-status-intensity = intensity { $intensity }
# $scene (String) - The scene name the game asked for.
edi-status-unknown-scene = unknown scene { $scene }
edi-status-idle = Games call EDI on localhost; Proton games reach it too
edi-scene-gallery = gallery
edi-scene-reaction = reaction
edi-scene-filler = filler

## Launch settings

edi-variant-default = default
# $variant (String) - The gallery's first variant.
edi-variant-first = { $variant } (default)
edi-variant-muted = None (muted)
edi-launcher-automatic = Automatic
edi-launcher-native = Native
edi-launcher-script = Shell script
edi-launcher-command = Custom command
# $name (String) - The Proton version.
edi-proton-newest = { $name } (newest)
edi-proton-fallback = umu-launcher or Steam Proton
edi-proton-automatic = Newest installed
edi-variant-label = Variant:
edi-launcher-label = Launch with:
edi-proton-label = Proton:
edi-script-label = Script:
edi-command-label = Command:
edi-options-label = Options:
# $program (String) - The script or executable that starts the game.
# $gallery (String) - The gallery folder.
edi-game-paths = { $program } · gallery { $gallery }
edi-no-script = No script selected
edi-no-executable-found = No executable found
edi-choose-script = Choose script
