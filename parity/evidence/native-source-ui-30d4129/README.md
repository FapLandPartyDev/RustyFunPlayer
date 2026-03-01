# Native source workflow and matched UI review at 30d4129

The independent X11 review covered all 14 paired 96 DPI states on the sealed development build. Thirteen full or content dimensions matched. The Serial Advanced comparison preserves both complete captures and lossless 175×243 views containing all nine retained fields, with independently verified edits and persistence. The source strip remained a single row. The plus and gear controls stayed reachable while tabs scrolled, and keyboard navigation, pointer removal, adjacent selection, and restart ordering passed. Real mpv and Serial also stayed active through orientation changes. [UI review](UI-REVIEW.md) · [Matched-state index](matched-index.json) · [Capture and replay archive](ui-evidence.tar.gz)

A separate native review exercised automatic fallback from a failing mpv IPC connection through actual Internal playback and a Serial PTY, and verified the complete interval after a manual disconnect. The first eligible tab won with both Whirligig and Internal ready, before and after changing their visible order. The pinned SR6 emulator accepted 29,226 commands across the retained traces. [Source scan review](SOURCE-SCAN-REVIEW.md) · [Runtime archive](source-scan-evidence.tar.gz)

These receipts cover the identified revision and tested interactions. Delivery still requires the exact installed and portable review packages.
