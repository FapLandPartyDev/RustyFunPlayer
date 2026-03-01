# Original Windows reference capture

This test-only .NET9 utility records the **unchanged public MFP1.32.1** main
window and its raw UIAutomation tree. It does not launch, resize, focus, click,
edit configuration, or approve the application. Run it in an interactive Windows
desktop, in a dedicated reference guest/profile, against the explicitly selected
MFP process. Do not run it against a personal session containing private content.

Build with the pinned SDK9.0.100, then run with the original .NET9.0.0 runtime:

```powershell
Set-Location tools/windows-reference
dotnet build -c Release -p:RestoreLockedMode=true
.\capture.ps1 -TargetProcessId 1234 -State idle-sr6 -OutputDirectory C:\MFP-reference\idle-sr6 -ReleaseArchive C:\MFP-reference\MultiFunPlayer-1.32.1.zip -StateEvidence C:\MFP-reference\idle-state.json
```

The output directory must be new. `manifest.json` records executable SHA256,
product/file version, target loaded CLR version/hash, desktop DPI, physical window/client bounds, and artifact
hashes. `window.png` includes the frame; `client.png` excludes it. `automation.json`
records controls, bounds, supported patterns, values, selection, ranges and tree
relationships. Tree truncation, disappearing elements, movement and Win32 errors
fail the capture. A failed capture can leave partial files without a manifest;
preserve them as failed evidence and use a new directory for a retry.

Every double in the accessibility record has hexadecimal IEEE754 `Bits` and a
round-trip `Text` value. This preserves signed zero and NaN payloads, including
the NaN step values exposed by normal WPF progress bars, without emitting invalid
JSON or replacing values with zero.
`TextUtf16` and `ValueUtf16` retain exact accessibility string code units,
including unpaired surrogates; the corresponding string fields are for display.
Password values remain redacted in both forms.

The wrapper bounds capture time to 90 seconds, saves stdout/stderr alongside the
directory, and writes a sibling `.failure.json` on error or timeout. A failure
record invalidates the capture even if a manifest exists. It terminates only
the capture tool. An exclusive sibling `.lock` reserves the output name before
log redirection; completed and failed attempts retain it. To capture an owned dialog instead of the main window, pass
`-WindowHandle` with its hexadecimal HWND, without `0x`. The manifest inventories
the process's top-level windows; a single selected window does not capture every
popup, tooltip or dialog automatically.

Run the original with .NET9.0.0 and an isolated, recorded working directory and
configuration. The utility verifies the official archive hash and every installed
archive member against it; the apphost hash alone would not identify managed
application code. It records the capture tool's runtime separately from the
target's loaded `coreclr.dll`. These checks bind files on disk, not an attestation
of process memory or arbitrary plugin state. Record configuration, fixtures,
plugins, working directory and interaction steps separately for every state.

The four loaded x64 CLR/JIT/WPF native modules are pinned by SHA256, verified
against Microsoft's SHA512-published9.0.0 runtime ZIPs in
[`runtime-pins.json`](../../reference/windows-1.32.1/runtime-pins.json). Native
Windows version resources use build numbers such as `9,0,24,52809`; they are
recorded as metadata and are not interpreted as package semantic versions.
The watchdog retains the child handle before waiting so Windows PowerShell5.1
can report its exit code; an unavailable exit code remains a failed capture.

`-StateEvidence` is a JSON file with this shape (use absolute file paths):

```json
{
  "Description": "Original1.32.1, SR6 preset, no connected media, vertical layout",
  "WorkingDirectory": "C:\\MFP-reference\\original",
  "InitialConfiguration": null,
  "Fixtures": [],
  "Plugins": [],
  "Steps": ["Launch unchanged original from the declared working directory"]
}
```

Use `null` configuration only for a documented first launch with no configuration;
otherwise provide the preserved initial configuration snapshot path. List fixture
and plugin files used by the state. The tool computes their hashes and records
the declared steps in `state.json`. This binds the supplied evidence, while the
reviewer must still verify it describes the running application. Accessibility
RawView exposes realized elements; virtualized/offscreen controls may require
separate interaction states. It does not provide complete model-state coverage.
The tool reacquires the accessibility root and rechecks native bounds, client
origin, visibility and DPI after capture. Runtime IDs and HWNDs can be recycled;
these checks detect some state races and do not establish an atomic UI snapshot.

`PrintWindow` can return a blank or stale WPF surface even when Win32 reports
success. Inspect every image against the visible application before accepting
it. This tool's output is always marked unreviewed. It does not assert visual
stability or complete application state from one accessibility snapshot.

Before capture, verify the downloaded framework-dependent release archive has
SHA256 `96018fc98d1c49f9ba6731691c2c05dde789cefe4e2473a5fb77837b4a5e13f2`.
Use source baseline `36c08fbb99ac9398a63ff1cca1bbf68cd2228a94` and preserve
each task-owned configuration/fixture with its hash. Existing checked-in1.32.0
screenshots are historical and cannot replace matched1.32.1 captures.

Capture equivalent original/port states at the same client size, DPI, theme,
device preset, input data, playback time and expanded controls. Start with idle
SR6, every source/output panel expanded, loaded script paused at fixed times,
axis settings/curve editor, repository configuration, shortcuts, dialogs,
horizontal layout and plugin views. The full view/control inventory remains the
acceptance checklist; these initial states do not define complete coverage.

Use the official Windows evaluation only within its license terms. Keep any VM
console and management ports on localhost. A guest is test infrastructure and
does not change the native Linux application's no-Wine requirement.
