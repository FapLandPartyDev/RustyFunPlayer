## The plugins dialog and the plugin views. Names and texts that plugins
## provide are shown as the plugin gives them.

plugin-plugins = Plugins
plugin-compile = Compile
plugin-compiling = Compiling
plugin-running = Running
# $error (String) - Why the plugins folder cannot be watched.
plugin-watch-failed = Cannot watch plugins: { $error }
# $error (String) - Why the plugin watcher stopped.
plugin-watcher-stopped = Plugin watcher failed: { $error }
# $error (String) - Why the plugins folder cannot be read.
plugin-read-failed = Cannot read plugins: { $error }
# $error (String) - What the file watcher reported.
plugin-watch-error = Plugin watch: { $error }
# $path (String) - The folder or file that cannot be read.
# $error (String) - Why it cannot be read.
plugin-folder-unreadable = Cannot read { $path }: { $error }
# $name (String) - The shortcut action's name.
plugin-action-ambiguous = More than one plugin registered { $name }
# $name (String) - The shortcut action's name.
# $error (String) - Why it cannot be invoked.
plugin-invoke-failed = Cannot invoke { $name }: { $error }
# $status (String) - The exit status of the helper process.
plugin-helper-exited = Plugin helper exited ({ $status })
plugin-action-unfinished = Plugin action did not finish
plugin-actions-closed = Plugin shortcut action connection closed
# $error (String) - Why the playback events stopped.
plugin-playback-events-failed = Plugin playback events: { $error }
plugin-playback-handler-unfinished = Plugin playback handler did not finish
plugin-view-collapse = Collapse plugin view
plugin-view-expand = Expand plugin view
