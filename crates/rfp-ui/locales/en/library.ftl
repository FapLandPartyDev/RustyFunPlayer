# Script repositories: the local libraries, Stash, XBVR and FapTap, and the
# script choice of each axis.

## Repository tabs

library-local = Local
library-local-enable = Enable local repository
# $repository (String) - The repository, such as Stash.
library-remote-enable = Enable { $repository } repository
library-local-title = Local repository
# $repository (String) - The repository, such as Stash.
library-remote-title = { $repository } repository
library-local-description = Searches the libraries below for scripts named like the media.
library-stash-description = Finds scripts for the playing media on a Stash server.
library-xbvr-description = Finds scripts for the playing media on an XBVR server.
library-faptap-description = Matches the script of a faptap.net video playing in the Web source.
# $repository (String) - The repository tab.
library-tab-enabled = { $repository }, enabled
# $repository (String) - The repository tab.
library-tab-disabled = { $repository }, disabled
library-repositories = Script repositories

## Remote repositories

library-invalid-endpoint = Enter a valid HTTP or HTTPS library endpoint
library-axis = Axis
library-endpoint = Endpoint
library-api-key = API key
library-local-match = Local match type
library-dms-match = DMS match type
library-match-axis = Match to axis
library-match-current-file = Match to current file
library-match-selected = Match selected only
library-match-all-first = Match all, use first

## Local libraries

library-index-preparing = Preparing library index
# $count (Number) - How many files the index lists.
library-index-files =
    { $count ->
        [one] Static index · { $count } file
       *[other] Static index · { $count } files
    }
library-index-unavailable = Static index unavailable
library-index-create = Create static index
library-index-rebuild = Rebuild static index
library-index-live = Use live search
library-add-prompt = Add script library
library-separate-multi-axis = Force multi-axis scripts into separate groups
library-group-by-basename = Group scripts by their base name
library-ignore-single-groups = Ignore single item groups
library-grouping = Grouping
library-libraries = Script libraries
library-libraries-help = Local libraries are searched for names that match the media. Enable recursion to include subdirectories.
library-libraries-empty = No libraries yet. Add a folder to search it for scripts.
library-recursive = Recurse subdirectories
library-open-location = Open location
library-add-folder = Add folder

## Script search and choice

# $error (String) - Why the search failed.
library-repository-local-error = Local script repository: { $error }
# $repository (String) - The repository, such as Stash.
# $error (String) - Why the search failed.
library-repository-remote-error = { $repository } script repository: { $error }
# $script (String) - The script name.
# $axes (String) - The axes the script moves, such as L0 R0.
library-script-choice = { $script }, axes { $axes }
library-choose-script = Choose script
library-clear-script = Clear script
