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
capture border around it while the run lasts. `--private WindowsTerminal` is
refused: its tabs can hold other programs, so the agent could see or type into
the wrong one. Start a shell in a console window of its own (`conhost.exe
powershell`) and name the shell. Esc twice stops everything.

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
| Act, drive | `SendInput`, every record tagged `EVENT_TAG` in `dwExtraInfo`; typed text goes one character per call with a 15 ms pause at every length (one burst lost and repeated characters in Windows 11 Notepad, and squeezing long lines down to 6 ms still corrupted 2,000-character runs, public #939); the brain refuses a Drive `type` line over 1,000 characters (about 15 s) and tells the model to split it; before each character after the first, a user key or button press, a scroll, lost hooks, a held modifier or another window in front stops the line and lets go of held keys; refused while the user holds left or right Shift, Ctrl, Alt or Win (keys the agent holds itself are left out); in Private mode every point and press must be on the target's window and keys go out only while it is in front; punctuation through `VkKeyScanExW` on the foreground layout | `keys.rs` (`drive`, `pace_typing`, `modifier_guard`, `require_on_target`) |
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

## Leitura Inteligente: `freefall-reader` (L1)

Um leitor local, separado do cliente: cole um texto, escolha uma voz
instalada e ouça frase por frase, com a frase atual destacada.

```powershell
cargo build --release --locked --manifest-path clients/Cargo.toml -p freefall-windows --bin freefall-reader
.\clients\target\release\freefall-reader.exe          # abre a janela
.\clients\target\release\freefall-reader.exe --vozes  # lista as vozes instaladas
.\clients\target\release\freefall-reader.exe --medir  # mede tempos, sem som
```

- **Uso.** Cole o texto no campo *Texto da aula*, escolha *Idioma*, *Voz* e
  *Velocidade* (0,75x, 1,0x, 1,25x, 1,5x) e pressione **Ouvir**. **Pausar /
  Continuar** mantém a posição, **Repetir frase** recomeça a frase atual,
  **Próxima** avança, **Parar** (ou Esc) interrompe e volta ao início. Mudar
  voz ou velocidade durante a leitura recomeça a frase atual com a nova
  escolha. Fechar a janela silencia o áudio e libera o player.
- **Teclado e leitores de tela.** Só controles padrão do Windows. Tab segue
  texto, idioma, voz, velocidade e os cinco botões; Alt mais a letra
  sublinhada vai direto ao controle. O destaque é a seleção do campo (cor do
  sistema, segue o alto contraste), repetido em *Frase atual* e em
  "Frase X de Y" (texto, não só cor), e nunca muda o foco. A linha de estado
  é uma live region educada: ações e erros são anunciados uma vez; o avanço
  automático de frase, não. Ciente de DPI por monitor (200%).
- **Voz.** `Windows.Media.SpeechSynthesis` gera a frase atual em memória e
  `Windows.Media.Playback.MediaPlayer` toca. Só uma frase por vez, numa
  thread de áudio própria, com um player por frase; cada ordem tem um número
  de geração e eventos de gerações antigas são descartados. A velocidade é o
  `SpeakingRate` do sintetizador (a API aceita 0,5 a 6,0). As vozes são as
  OneCore instaladas no Windows (Configurações > Hora e idioma > Fala); as
  vozes "naturais" do Narrador não aparecem nesta API. Sem voz pt-BR, a
  janela avisa como instalar; nada é baixado ou ativado sozinho. Escolher
  uma voz brasileira para um texto em inglês muda a pronúncia, não traduz.
- **Texto.** Até 100.000 caracteres Unicode (não bytes). Acima disso, ou com
  caractere NUL, a janela explica e não lê nada: não há corte silencioso. A
  segmentação separa parágrafos e frases e preserva números decimais
  (2.5, 3,50), URLs, abreviações (Dr., Sra., pág.) e siglas (U.S.A.); frases
  com mais de 500 caracteres são divididas numa pausa ou num espaço. O
  limite de 200 caracteres da árvore de acessibilidade não se aplica aqui.
- **Privacidade.** Sem rede, sem chave, sem brain, sem token. O texto é lido
  literalmente (sem SSML), fica só na memória deste processo e não vai para
  log, disco, área de transferência ou outro programa. O leitor não lê a área
  de transferência por conta própria, não captura a tela, não simula teclado
  ou mouse e não registra atalhos globais.
- **Código.** `src/bin/reader.rs` (entrada), `src/reader/mod.rs` (texto,
  estados e testes, compila em qualquer SO), `src/reader/voice.rs` (voz) e
  `src/reader/window.rs` (janela). `build.rs` embute, só neste binário, o
  manifesto dos Common Controls 6 (visual atual dos controles).
  `cargo test --locked --manifest-path clients/Cargo.toml -p freefall-windows --bin freefall-reader`
  roda os testes da lógica em qualquer SO, offline.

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
the release client in `bin\` (added to PATH), the python.org Windows
embeddable Python in `brain\python\` (version and SHA-256 pinned in the
script), the brain and its dependencies next to it, `freefall-brain.cmd`
to start it on loopback, and `freefall.cmd`, the Start menu entry. Only
`bin\` goes on PATH, so `bin\freefall-brain.cmd` runs the brain launcher one
folder up: `freefall-brain.cmd` (arguments pass through, e.g. `--port 8799`)
and `freefall-windows` both work by name in a new terminal (public #1105).

- **Started by hand.** `freefall-windows` run from a terminal, without
  `--fake`, starts the bundled brain itself when nothing listens at `--brain`
  (public #1213: it used to stop at "connection refused"). It finds the brain
  one folder above its own `bin\` (`brain\python\python.exe`), runs it the
  way `freefall-brain.cmd` does on the `--brain` port, waits up to a minute
  for it to listen, prints its notes (a missing model key, for one), and
  stops it when the run ends; the brain also exits when the client's pipe to
  it closes. If the brain exits before it listens, never listens, or dies
  during the run, the error ends with the brain's own output, one `brain:`
  line each. A brain that already listens is used as is. `--fake` never
  starts one (it is the Start menu entry's check), and a client outside an
  install adds how to start a brain to "cannot reach the brain".

- **What a user sees.** The installer shows the license, its progress and a
  last page that says where Freefall was installed and that it is in the
  Start menu (WiX's UI extension, pinned to the WiX version). The Start menu
  entry "Freefall" (all users) runs `freefall.cmd`. It first says that the
  Windows preview plans each task and shows what it would do, and does not
  click or type yet. It starts the brain in its own minimized window through
  `freefall-brain.cmd`, unless a brain already answers. It waits up to a
  minute for the connection check to pass (`freefall-windows --fake` with no
  task: fake backends, so the check installs no input hooks and captures no
  screen), then asks for tasks and runs each one with `freefall-windows` in
  dry-run. `cmd.exe` runs both launchers, so no new program ships for them;
  the build writes them with CRLF line ends. Apps and features lists Freefall
  with links to the project and its issues, and removes it.
- **Install check.** The `msi` CI job and the release job run
  `packaging/check-msi.ps1` on the runner after the build. It installs the
  MSI silently and checks the Apps and features entry (name, version,
  publisher, uninstall command), the Start menu entry and its target, the
  installed files, that the installed brain imports, and, with the PATH a
  new terminal gets, that `freefall-brain.cmd` and `freefall-windows` are
  found by name and the brain starts by name. Then it uninstalls
  and checks that the entry, the Start menu entry and the folder are gone.

- **Signed Python.** Windows Smart App Control, which runs only signed or
  reputable code, blocked the unsigned `_asyncio.pyd` and `_overlapped.pyd` of
  the earlier standalone CPython, so the brain could not start (public #810).
  python.org's embeddable Python is signed, and the build fails unless every
  `.exe`, `.dll` and `.pyd` in it has a valid signature from an exact,
  expected signer, matched by certificate thumbprint and common name: the
  Python Software Foundation for everything except `vcruntime140.dll` and
  `vcruntime140_1.dll`, which are Microsoft's: their own signature ("Microsoft
  Windows Software Compatibility Publisher"), or the Windows system catalog's
  ("Microsoft Windows"), which Windows can report instead because it ships the
  same DLLs. The SHA-256 pin on the archive fixes the files themselves. A
  failed check lists every file that did not match.
- **Hash-locked dependencies,** as the macOS DMG does: every dependency is an
  exact pin in `pyproject.toml` (with `pywin32`, mcp's Windows-only
  dependency, under a `sys_platform == 'win32'` marker), installed from
  `scripts/brain-lock-windows.txt` (`python3 scripts/dmg_brain.py lock`
  regenerates it with `uv pip compile --python-platform x86_64-pc-windows-msvc
  --generate-hashes`) with `--require-hashes --no-deps`, wheels only, from
  PyPI only, with `PIP_CONFIG_FILE` set to the null device and no `PIP_*`
  variable from the build machine. The build fails if the lock and the pins
  differ or if pip installed anything that is not an exact pin. The embeddable
  Python has no pip, so a host Python of the same minor version installs into
  its `Lib\site-packages` through a throwaway build venv, and the brain itself
  is built offline (`--no-build-isolation --no-index`) with the locked
  setuptools.
- **Only what the brain runs,** as the macOS DMG does (`PRUNE_SITE` in
  `scripts/dmg_brain.py`). setuptools is left out after the build: its
  unsigned launchers would ship, and its `distutils-precedence.pth` would run
  at every brain start. Of pywin32 only what mcp imports stays: `pywintypes`,
  `win32api`, `win32con` and `win32job` (with `_win32sysloader` and the
  pywintypes DLL). Pythonwin, COM, ISAPI, the service host, the demos, tests,
  headers and the other extension modules are left out. The build, and the
  install check on the installed copy, import these modules and fail if they
  do not load.
- **Still unsigned:** the client and the compiled parts of some dependency
  wheels (cffi, cryptography, msgpack, pillow, pydantic-core, pywin32,
  rpds-py, websockets). The build prints them; Smart App Control judges those
  by reputation.
- **Isolated brain:** `freefall-brain.cmd` runs `python.exe -I -B`, so user
  site-packages, `PYTHONPATH` and `PYTHONUSERBASE` cannot load code into it.
- **No build-machine paths:** the client is built with `--remap-path-prefix`
  for the checkout and the cargo home, pip installs with `--no-compile`,
  `direct_url.json` and the console-script launchers are removed, byte-code is
  compiled once with
  `python -B -m compileall -f -s <stage> -p brain\python --invalidation-mode unchecked-hash`,
  and the build fails if any staged file still names the checkout, the stage
  folder or the cargo home.

It builds a file; it does not sign, upload or publish. The `msi` CI job runs it
on every pull request, with Python 3.13 as the host.

```
pwsh clients/windows/packaging/build-msi.ps1 -HostPython python
```
