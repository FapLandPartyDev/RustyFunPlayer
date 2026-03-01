# XBVR hosted scripts on the e2546df Linux archive

The sealed x86-64 Release executable ran with unchanged XBVR 0.4.40, real mpv and a kernel PTY in an isolated Linux desktop. Selected Only, All Use First and Match to Current File each loaded the expected hosted script in two application launches. Each case produced exact Serial positions of 3200 and 6799 before and after restart and preserved its repository setting. [Package and peer provenance](independent-provenance.json)

All three captures matched their raw PTY streams byte for byte. The SR6 emulator accepted **3,372 commands** at their recorded cadence and reached all six exact final targets. [Timed replay receipts](wire-replay.json)

The first fixture reached the hosted script but failed because it omitted sysfs and the Serial enumeration helper panicked. A fresh fixture supplied sysfs and completed the independent device discovery preflight. The successful runs used synthetic media, disabled XBVR's periodic jobs and external sites, and recorded zero outbound HTTP proxy requests. Their scope covers hosted playback through the tested portable executable. [Independent review, fixtures and both outcomes](independent-runtime.tar.gz)
