# Freefall for Windows

The Windows client: the shared Rust core (`../core`) plus real Windows
backends. One binary, `freefall-windows`, talks to the brain over the loopback
WebSocket like the macOS app does.

```
freefall-windows [--brain ws://127.0.0.1:8765/v1/session]
                 [--text "..." | --voice-file request.wav | --listen SECONDS]
                 [--mode dry-run|background|guide|drive] [--private APP] [--seconds N]
freefall-windows --fake ...      # fake backends, any OS: nothing captured or touched
```

**Tray app (push to talk).** `freefall-windows --tray [--mode MODE]
[--brain URL]` puts an icon in the notification area. Hold **Ctrl+Space**,
say what you want and let go: the recording runs as one request, in its own
`freefall-windows --voice-file` process (the same command line as above,
with its capture disclosure, consent overlay and Esc twice), and the reply,
or the reason it failed, comes back as a notification. A tap under 300 ms is
ignored and one request runs at a time. Right-click the icon to pick the
mode (Background by default, as on macOS) or quit. If nothing answers at a
loopback brain URL, the tray starts the brain once, with `FREEFALL_PYTHON`,
the installer's `brain\python\python.exe`, or a checkout's
`.venv\Scripts\python.exe`, logs it to `%LOCALAPPDATA%\Freefall\brain.log`,
and stops it on Quit. The brain runs in a Windows job tied to the tray, so it
also stops when the tray is ended any other way (a crash, Task Manager).

**Model and API keys.** The tray's **Model** menu offers the same providers
as the macOS app (OpenAI by default; Anthropic, Gemini, OpenRouter,
DeepSeek, Local with Ollama, the ChatGPT plan, Demo). Picking one is saved
and restarts the brain the tray started with `--provider` and only the keys
that brain needs: the provider's, plus the OpenAI key, which the brain uses
for speech to text. `--tray --provider NAME` pins one for a single run.
Keys live in Windows Credential Manager, per user and on this PC only
(`Freefall:OPENAI_API_KEY` and so on): **Set ... key** in the menu, or
`freefall-windows --set-key openai`, asks for the key in a console with
echo off. The key is never accepted on the command line. `--keys` lists
which keys are saved (never their values) and `--delete-key PROVIDER`
removes one. A key already set in the environment is used when none is
saved.

**Voice.** `--listen 15` opens the default microphone, records your request
for up to 15 seconds (Enter sends sooner) and closes it again; the client
says when the microphone is on and off. `--voice-file` sends a WAV file
instead (any rate, mono or stereo, 8 to 32 bit PCM or float). Either way the
audio goes to the brain as push to talk does in the macOS app: PCM16 24 kHz
mono, then `input.audio.end`; the brain transcribes it with its `--stt`
setting and plans from what you said. No speech, or no speech-to-text key,
ends the run with the brain's reason instead of waiting. The microphone is
read before the brain is contacted and before any frame is shared. Windows
must allow desktop apps to use the microphone (Settings > Privacy & security
> Microphone).

Dry-run is the default. Full screen is the default capture scope; `--private
APP` (the executable name, e.g. `notepad`) binds the session to the topmost
running instance of that app (pid plus process creation time). The client
prints what it shares before the first frame, and Windows draws its yellow
capture border around it while the run lasts. Esc twice stops everything.

Command results and replies go to stdout. The exit status is 0 when the task
is done, when you stopped it with Esc twice, or when there was no `--text`
(a connection check); 1 when the brain stopped the task, `--seconds` ran out
first or the run failed (no brain, for one), with the reason on stderr; 2 for bad arguments, including a blank
`--text`. The Linux client (`freefall-linux`) shares this runner.

If every build script fails on Windows with `LNK1104: cannot open file
...build_script_build-*.exe`, the checkout path is too long: files under
`clients\target` add about 130 characters, and the linker cannot open paths
over 260. Clone to a shorter path, or point Cargo at a short folder for the
session:

```powershell
$env:CARGO_TARGET_DIR = "C:\ft"
```

## What each part does

| Part | Windows API | Decisions (tested on any OS) |
|---|---|---|
| Process identity, window list | `OpenProcess` + `GetProcessTimes` (exited processes refused), `EnumWindows`, `IsWindowVisible`, `IsIconic`, `DWMWA_CLOAKED`, `DWMWA_EXTENDED_FRAME_BOUNDS` | `winlist.rs` |
| Capture, full screen | Windows.Graphics.Capture monitor item, D3D11 staging readback, WIC JPEG | `frame.rs` (crop, downscale to 1920 wide) |
| Capture, Private mode | one capture item per top-level window of the target, composited on black; no window or a failed window capture means no frame; `Frame.owner` is the target | `frame.rs` (composite), `winlist.rs` (paint order) |
| Accessibility | `IUIAutomation`, `ElementFromHandleBuildCache` on the target's windows, one cache request (control view, subtree) | `uia.rs` (`to_ax`, rect mapping, re-locating an element) |
| Secure fields | `IsPassword` cached; the value is never in the cache request and is read afterwards for plain fields only, never for a password field or under one; a password field is never acted on by element | `uia.rs` (`reads_value`, `plan_act`) |
| Act, background | `InvokePattern`, `TogglePattern`, `SelectionItemPattern`, `ExpandCollapsePattern`, `ValuePattern.SetValue`, `SetFocus`; raw lines as messages posted to the target's own windows (`WindowFromPoint` checked against the target; keys go to the target thread's focus window, or, when Windows reports none because the app is in the background, its caret window, active window, then topmost window). The pointer never moves. Shortcuts with modifiers need drive mode. | `uia.rs` (`plan_act`), `background.rs`, `winlist.rs` (`first_window`) |
| Act, drive | `SendInput`, every record tagged `EVENT_TAG` in `dwExtraInfo`; refused while the user holds left or right Shift, Ctrl, Alt or Win (keys the agent holds itself are left out); in Private mode every point and press must be on the target's window and keys go out only while it is in front; punctuation through `VkKeyScanExW` on the foreground layout | `keys.rs` (`drive`, `modifier_guard`, `require_on_target`) |
| Held keys and buttons | what the agent holds (`hold control`, `hold mouse`) is tracked and let go of on Esc twice, takeover, `release all`, a `SendInput` that Windows cuts short (including a character left half typed) and exit; `computer.input.nack` lists what was released | core `plan::Held`, `Input::release_all`; `keys.rs` |
| Microphone (`--listen`) | WASAPI shared mode on the default capture device, `AUTOCONVERTPCM` to PCM16 24 kHz mono, open only while one request is recorded | core `audio.rs` (WAV reading, mixing, resampling, the brain's 120 s cap) |
| Esc twice, takeover | `WH_KEYBOARD_LL` and `WH_MOUSE_LL` on their own thread, never swallowing input; the session polls them between brain messages and before every command; if the hook loop fails (`GetMessageW` returns -1) the session stops as if Esc was pressed twice | `hooks.rs`, core `safety.rs`, `session.rs` (`poll_user`) |

Esc twice stops the session in every mode. Takeover (user input interrupting
the agent) applies while commands run or the agent holds a key or button,
and not in background or guide mode, as in the macOS app: the rest of the
batch never runs and held keys are let go.

Esc twice may not reach Freefall while a window running as administrator
has focus: Windows does not pass input meant for an elevated window to a
non-elevated process's hooks. Click a normal window first, or close the
terminal running `freefall-windows`. The client says so before the first frame.

## Consent: drive mode and confirmations

An on-screen overlay asks before the agent uses your real mouse and keyboard.
It is one click-through, topmost window that never takes focus and is left
out of screen capture, so the brain never sees it. It shows the agent's own
pointer with a small tag ("Clicking", "Typing", "Needs your OK", "Done") and,
when a question is waiting, a card with **Approve** and **Deny**.

- `--mode drive` asks once, before anything is shared: "Let Freefall use your
  mouse and keyboard until this run ends?" No answer in 30 seconds, Deny or
  Esc twice ends the run with nothing shared and nothing touched.
- Each risky step the brain flags (`confirm.request`: sending, deleting,
  paying, signing in) shows its summary on the card. The wait is the brain's
  countdown, at most 10 seconds as on macOS. Anything but Approve is no.
- While a question is up, moving the mouse to the card and clicking it is the
  answer, not a takeover; Esc twice still stops everything.

The overlay is `src/win/overlay` (drawing vendored from
[carbongotfound/reach](https://github.com/carbongotfound/reach), MIT, see
[THIRD_PARTY.md](THIRD_PARTY.md)); what it decides is `src/consent_ui.rs`,
tested on any OS. The drive fixes above passed `tests/e2e_windows.rs` on a
real Windows 11 desktop (2026-12-16). The overlay itself has not been run on
a real desktop yet: it compiles for Windows and its decisions are tested
with fakes.

The session sends `platform: "windows"` in `session.create`, so the brain plans
ctrl shortcuts (`cmd` is the Windows key there), the safety gate confirms
Shift+Delete and checks other combos for risk, and typed text goes through
the Windows shell deny rules.

Coordinates: the client is per-monitor DPI aware (v2), so global points are
physical pixels and every display reports scale 1. Full-screen capture uses
the primary monitor (display 1). At startup, `--private APP` picks the monitor
showing the largest part of the app's topmost visible window. It stays on
that monitor for the session. If you move the app to another monitor, start
a new session there.

## Tests

```
make test-windows      # every decision above, on any OS
make check-windows     # the real backends type-check for x86_64-pc-windows-msvc, warnings denied
make test-clients      # plus the real brain: tests/brain_platform.rs checks ctrl is planned for this client
```

`tests/e2e_windows.rs` runs on a real Windows desktop only (the
`windows-latest` CI job sets `FREEFALL_WINDOWS_E2E=1`): it starts the brain
with a scripted fake model and the fixture app (`src/bin/fixture.rs`: a Name
field, a Password field holding a known secret, a button), binds to the
fixture in Private mode, types into the field and presses the button through
UI Automation, and checks that the fixture saw the press, the secret never
appeared in any tree, every read and frame was the fixture's, a full-screen
frame is a JPEG of the primary display, and the hooks turn the user's Esc
twice into a stop while ignoring the agent's own tagged Esc.

## What has never run on real Windows

Everything under `src/win/`, the fixture app and `tests/e2e_windows.rs` have
only been type-checked (`make check-windows`); there was no Windows machine
and the `windows-latest` CI job is waiting on GitHub Actions billing. The
first run there is the real test of: capture (monitor and per-window, the
first-frame wait, resize handling), the WIC JPEG settings, the UIA cache
request and pattern calls, posted background messages, SendInput, the hooks,
the fixture's element numbering, and the MSI. The OS-neutral modules listed
above are fully tested on macOS.

## Packaging

`packaging/build-msi.ps1` builds `Freefall-<version>-x64.msi` (WiX 5, pinned):
the release client in `bin\` (added to PATH), a standalone CPython in
`brain\python\` checked against the SHA-256 you pass, the brain installed into
it from this checkout with its exactly pinned dependencies (wheels only), and
`freefall-brain.cmd` to start it on loopback. No path of the build machine
ships: the client is built with `--remap-path-prefix` for the checkout and
the cargo home, pip installs with `--no-compile`, `direct_url.json` and the
`Scripts\` launchers are removed, byte-code is compiled once with
`python -B -m compileall -f -s <stage> -p brain\python --invalidation-mode unchecked-hash`,
the brain runs with `-B`, and the build fails if any staged file still names
the checkout, the stage folder or the cargo home. It builds a file; it does
not sign, upload or publish. The `windows-msi` CI job runs it when the
`FREEFALL_PY_URL` and `FREEFALL_PY_SHA256` repository variables are set.

```
pwsh clients/windows/packaging/build-msi.ps1 -PythonUrl <install_only archive URL> -PythonSha256 <hex>
```

## Manual confirmation card on Windows

Run `clients/scripts/manual_confirm_notepad.ps1 -Python <python.exe> -Client <freefall-windows.exe>` in PowerShell 7 on an interactive desktop, after closing other Notepad instances. The script opens an empty disposable file in a unique temporary directory and starts a loopback-only test brain. Focus the document before starting the client. The fixture forces a confirmation for exactly `type "FREEFALL CONFIRM TEST"` in a private background session bound to Notepad and denies other commands. No session handshake is modified.

Run it four times, closing the document without saving between runs: approve and check that the marker appears once; deny and check the document stays empty; leave the card unanswered for 10 seconds and check it stays empty; press Esc twice while the card is displayed and check the session stops and the document stays empty. Record whether the card appeared and each outcome. The file is disposable; the script prints its directory for cleanup. This procedure uses real windows and input and was not run as part of the automated tests.
