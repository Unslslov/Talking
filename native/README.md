# Talking for Windows

Run `Talking.cmd` in the project root. It builds the app on the first run. After changing the source, close Talking and any talking-bridge processes, run `native\build.cmd` and start it again. See [requirements and first run](../README.md#install). Settings are stored in `%LOCALAPPDATA%\Talking\settings.json`. Listening and automatic approval are off at startup.

The app starts in English, and [the language](../docs/guide.md#interface-language) can be changed in Settings. English messages of the Rust part are in `lang.txt`, and Russian labels of the interface are in `ui/lang.ts`. Add a translation there when you add a message.

The look is set by values in `ui/tokens.css`. `ui/theme.ts` and `src/themes.rs` put [themes](../docs/themes.md) on top of it. Use a value instead of a colour when you add styles, so themes reach the new part too.

## Windows installer

Run `native\build.cmd installer` from a Git checkout to build the x64 application and `native\target\release\Talking-Setup.exe`. The packaging step uses pinned downloads of NSIS and the original VB-Audio driver ZIP. It takes account.yml from the committed template. Do not put credentials in the template. The driver ZIP remains a separate file beside the unpackaged executable for local testing. Distribute only Talking-Setup.exe. The installer does not sign the app or the installer.

To check the payload without changing the registered installation, run `./installer/build.ps1 -Probe` then `./installer/check.ps1` from native after a release build. This test build skips Start shortcuts, uninstall registration and driver setup. To check a machine with VB-CABLE already installed, run `cargo test --locked --bin talking installed_driver_is_ready -- --ignored`. With calls disconnected and VB-CABLE installed, run `node smoke.cjs release --cable-check` to play a brief test phrase through the cable and verify the meter, routing and stop controls. See [call setup](../docs/guide.md#voice-in-calls) and [VB-Audio distribution terms](https://vb-audio.com/Services/licensing.htm).

## Quick start

- Ctrl + Enter runs a command. The first request creates a Harness session, unless Talking uses a direct connection. New session clears the context of the current dialogue in the app.
- F8 or the microphone button next to Run starts and ends dictation. Cancel recording discards it. Listen turns on continuous local recognition. After the wake word alone, you have 8 seconds to say a command.
- Pressing Esc twice stops the task. Ctrl + Alt + F12 stops the task and also turns off listening and automatic approval. Actions already performed are not undone.
- In Window mode, select a window from the list. My Computer gives access to Windows and your own Chrome. Ubuntu offers a preview and export of Result.txt.
- Restrictions check commands and their declared consequences. They do not guarantee protection from actions the model misjudged. Consider what personal data is within reach before you turn on automatic approval.

## Connections

Chrome uses the extension in `chrome_extension`. In Connections press Register, then reload the extension at `chrome://extensions` and check the connection. Registration changes the path to the `local.talking.chrome` handler in HKCU for the current user.

For MCP, copy the configuration for Windows, WSL or Codex from Connections. It points to `talking-bridge.exe` with the `--mcp` parameter. The client connects locally to the running app. Changes to settings and source files need separate consent. Before an edit, the previous version of the file is saved in `%LOCALAPPDATA%\Talking\mcp-backups`. Rebuild the app to apply changes to Rust and TypeScript.

For a phone, [build TalkingMic.apk](../docs/microphone.md#wi-fi-microphone-without-adb) on your own PC. The script creates the matching `%LOCALAPPDATA%\TalkingMic\server.pem`. Select the PC's network address. The one-time PIN works for up to five minutes, and the receiver closes after five wrong attempts. ADB needs the tools in `bin\scrcpy-win64-v5.0.1`.

## Build

Close the app and run `native\build.cmd`. You need Rust for MSVC, Visual Studio Build Tools with C++, the Windows SDK, Node.js and npm. Running the app needs WebView2 and the project files. Keep both EXE files in `native\target\release`. If the handler path changes, register Chrome again.

Speech recognition is in `src/speech.rs`: GigaAM v4 through ONNX Runtime, which is loaded from `%LOCALAPPDATA%\Talking\speech` when the microphone is turned on. `src/install.rs` holds the addresses and checksums of [the downloaded files](../docs/guide.md#speech-recognition). `src/hex.rs` is the other way: it starts `hex.exe service --embedded` and talks to its local API. WSL and Harness are not needed if an OpenCode key is saved in Connections. Harness needs Ubuntu on WSL2, a configured `dsh`, `account.yml` and the provider's credentials. `acp.sh` starts `dsh` in read-only mode. The virtual machine uses `runner.sh`, `desktop/vm.py`, `desktop/guest.py` and a QEMU setup installed in WSL.

## Checks

Run these from `native` with the main window closed.

    npm.cmd run build
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    cargo test --bin talking -- --include-ignored
    cargo build --locked --release
    npx.cmd playwright-core install chromium
    npm.cmd run check
    node smoke.cjs release --vm

`npm run check` opens the built window and the Chrome extension in a private Chromium: `check/window.mjs` plays the backend and presses the buttons, `check/extension.mjs` calls the commands of the extension on test pages. `src/flow.rs` runs whole tasks of the agent with a model and Chrome played by the test. Tests keep their files in the temporary folder and do not touch your settings. GitHub runs the build, these checks and the Rust tests that are not marked as ignored for every push to `main`.

`speech::tests::parity` compares recognition with the original code of GigaAM. Set `TALKING_SPEECH_TEST` to a folder with the model, `ref.pcm` (16 kHz, 16 bit, mono) and `ref.json`, which lists the numbers of word pieces for packets of 160, 320 and 640 ms and for the whole recording (`0`). `install::tests::package` needs `TALKING_SPEECH_PACKAGE`, the path of the ONNX Runtime package.

The TLS test needs `python.exe` with the standard library. The `hand::tests::focus_returns` test checks that focus is returned, using two processes. The `hand::tests::window` test opens its own window and checks the virtual mouse. `overlay::tests::below_the_drawing` checks when a drawing must disappear. These window tests compete for the focus, so run them one at a time with `--test-threads=1`. `fixture.py` runs in WSL through `python3`.

The second `cargo test` command also uses the speech model with WAV files from `bin`, the TLS certificate and the APK, and creates and resumes a Harness session without sending text to the model. The end-to-end test starts a copy of the EXE with temporary settings, a test Windows window, and local stand-ins for ACP and Chrome. The `--vm` parameter includes a real temporary Ubuntu.

### Optional model comparison

To run the network test from PowerShell in `native`, set `$env:TALKING_FREE_BENCH = "1"` for this session and run `cargo test --locked --bin talking -- --ignored --exact flow::free_benchmark --nocapture`. Clear the flag afterwards with `Remove-Item Env:TALKING_FREE_BENCH`. Leave it unset for normal test runs.

The test uses the MiMo Free model over Direct (adapter 0) and WSL Harness (adapter 1). It sends five synthetic button choices per connection, checks each returned ID and never executes the reply. The first Harness sample includes session startup. A transport or quota error stops further requests on that connection. Compare only successful responses and report failures separately.

### Show only checks

Run `node smoke.cjs debug --guide-chrome` after building the debug binaries to include an isolated visible Chromium window. The test uses a local model and simulated native messaging responses. It checks refusal of a click and a mixed batch, a correction, drawing without input, local removal and loss of the target tab. It also checks an interrupted Chrome series, a no-op button with a click counter and a menu that opens after a delay. The Windows walkthrough uses simulated user actions to verify two successive hints, a checkbox change, manual confirmation and cancellation. The same fixture saves a reviewed sequence to disposable Memory, replays it, denies execution, approves two clicks and verifies deletion. Run the ignored silent_output test to check Windows speech and cancellation with zero output volume. The MCP checks bind two same-title windows, reject a second connection, inspect controls, operate two virtual pointers, preview, refuse and approve input, watch changes and release access. The WinForms fixture reads the selected text after each approved drag and clears it before reversing direction. Set `TALKING_DRAG_TRIALS=20` to exercise twenty independent selections instead of three. The extension's actual tab and document checks run separately in `npm.cmd run check`.

### Computer audio checks

See [Computer audio](../docs/guide.md#computer-audio) for the controls. Run the ignored loopback::tests::own_process test on a Windows machine with a float playback device. It plays a very quiet test signal and checks for nonzero samples from that process only. The ignored loopback::tests::caption_fixture test expects the installed GigaAM files and TALKING_TEST_PCM pointing to raw mono 16 kHz signed 16-bit little-endian PCM with the Russian word «проверка». Neither test uses the microphone or a remote model.
