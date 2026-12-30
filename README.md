<p align="center">
  <img src="native/icons/logo.svg" width="96" alt="Talking logo">
</p>

<h1 align="center">Talking</h1>

<p align="center">Tell your Windows PC what to do, by voice or text.</p>

<p align="center">
  <a href="#install"><img src="https://img.shields.io/badge/platform-Windows-6a4dff" alt="Platform: Windows"></a>
  <a href="native/README.md"><img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri-ff2f6d" alt="Built with Rust and Tauri"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="License: MIT"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="docs/guide.md">User guide</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="SECURITY.md">Security</a>
</p>

<p align="center">
  <img src="docs/images/main.jpg" width="840" alt="Talking main window with a glowing orb and a command field">
</p>

Talking turns a request into actions in Windows programs, your own Chrome or a disposable Ubuntu desktop. The model proposes steps, and Talking checks each one before carrying it out. You can keep working in another window, correct the agent as it goes, or stop it at any moment.

> [!NOTE]
> Talking starts in English. You can switch to Russian in Settings, and the app remembers your choice. [Voice commands](docs/guide.md#voice-phrases) work in both languages.

## Install

For Windows x64, run **Talking-Setup.exe** if supplied with your release. It installs the app for the current user. WebView2 is required. The optional [VB-CABLE by VB-Audio](https://www.vb-cable.com/) component is donationware. Consider supporting VB-Audio with a donation. You can install it later in [Voice settings](docs/guide.md#voice-in-calls). Windows may require administrator approval for the driver. Restart Windows after driver installation.

To [build the installer](native/README.md#windows-installer) or run from source, you need:

- Windows 10 or 11, 64-bit
- Git and Node.js 22.12 or later with npm
- Rust 1.92 or later for MSVC
- Visual Studio Build Tools with C++ and the Windows SDK
- WebView2 Runtime

Links and everything needed for the optional features are in [Dependencies](docs/dependencies.md).

```powershell
git clone https://github.com/Unslslov/Talking.git
cd Talking
.\Talking.cmd
```

## Quick start

1. Open **Settings** and set the model connection to **Direct**.
2. Pick the **MiMo-V2.6-Flash Free** model, which works without a key. For other models, save a key in **Connections**: OpenCode, OpenAI, Anthropic, Google Gemini, DeepSeek, OpenRouter, xAI, Groq, Mistral, Ollama Cloud or [your own server](docs/models.md#keys-and-services).
3. Leave **No confirmations** off, type "What is two plus two?" and press **Ctrl + Enter**.

Model availability depends on the provider. Voice, Chrome, a phone microphone and Ubuntu are [optional extras](#optional-components).

## Screenshots

| Working on a task | Choosing a model |
| :---: | :---: |
| <img src="docs/images/working.jpg" alt="The caption shows the current stage while a task runs"> | <img src="docs/images/models.jpg" alt="Models shown as coins"> |

## Features

**Control**

- **Windows programs.** Finds and starts apps, presses buttons, fills in fields, scrolls, drags and types.
- **Your own Chrome.** Works in the tab you already have open, or opens one in the background, with your existing sign-ins.
- **Ubuntu desktop.** Runs a separate virtual machine that resets after every task.
- **Drawing on the screen.** Ask where something is, and Talking points it out with boxes, arrows, lines and labels, over programs and over open pages in Chrome. It does not click anything.
- **Short answers.** The result comes first, in a sentence or two, with lists and links where they help.

**Working alongside you**

- **Its own mouse.** A virtual pointer works in the background without touching yours. You can change its look.
- **Your focus stays put.** If a program jumps forward while Talking acts, the focus returns to your window.
- **Changes on the go.** Correct a running task by voice or text. The model's reply is interrupted at once.
- **A real conversation.** Turn on Conversation and just talk, without the wake word, even while it works. The model tells what is meant for it from talk nearby.
- **Call it any time.** Say the wake word to pause the agent and give it new instructions.
- **Your own look.** Themes change every part of the app, down to the orb and the drawings on the screen. Ask Talking for a new one and it makes and puts it on by itself, or [write one](docs/themes.md) from a few text files, without building the app.

**Speed**

- **Listening while you speak.** Words are recognized as you say them. The agent pauses as soon as it hears its name, and a request goes to the model at the first short pause.
- **Simple commands run locally.** Opening a known app needs no model.
- **Actions on the fly.** One model reply can contain up to 8 steps. With a direct connection, steps in Windows run while the model is still writing the rest.
- **Live vision.** The selected window is watched at about five frames per second, and the model gets a fresh image when it changes.

**Safety**

- **A pause before risky steps.** Talking asks before paying, sending, deleting, installing or changing access. You can allow messages, deleting or everything on one site or in one program, right in the question or in Settings. Paying and access are always asked about. A task that goes from the browser to your files asks once. Commands run in a [terminal of their own](docs/how-it-works.md#the-agent-terminal), as a separate Windows user without internet that deletes files only if you allow it.
- **Restrictions.** Forbid deleting, editing, sending, starting programs or taking screenshots.
- **Silence is not consent.** The agent's confirmations wait for your answer.
- **Quick stop.** Press **Esc** twice, or **Ctrl + Alt + F12** to also turn off the microphone and bring confirmations back.

These checks are rules, and they can make mistakes. Read [Security](SECURITY.md) before giving Talking access to important data.

## Everyday controls

```text
Ctrl + Enter        Run the command
F8                  Start or finish dictation
"DeepSeek, …"       Give a command by voice, or refine the running task
"DeepSeek"          Pause the agent and tell it what to do
"Continue"          Continue the paused task
"Stop, DeepSeek"    Stop the task
Esc Esc             Stop the task from any window
Ctrl + Alt + F12    Stop everything and turn the microphone off
```

"DeepSeek" is the default wake word. You can change it and the stop phrase in the app. The [phrase list](docs/guide.md#voice-phrases) shows what to say in English and Russian.

## Optional components

| To use | You need |
| --- | --- |
| Voice | About 280 MB of files: open **Connections** and press **Download** under Voice. [Whisper and other models](docs/guide.md#hex) work through Hex |
| Chrome | The unpacked extension from `chrome_extension`. See [Chrome setup](docs/chrome.md) |
| A phone as the microphone | Talking Mic over Wi-Fi, or ADB. See [Phone microphone](docs/microphone.md) |
| Ubuntu desktop | WSL2, KVM, QEMU and your own guest image. See [Ubuntu](docs/ubuntu.md) |
| Harness instead of a direct connection | WSL2 with a configured `dsh`. See [Models](docs/models.md) |

The full list with versions and licenses is in [Dependencies](docs/dependencies.md). In the app, **Check components** shows what was found.

## Documentation

| Page | What is inside |
| --- | --- |
| [User guide](docs/guide.md) | Commands, voice, settings, confirmations and the interface language |
| [Dependencies](docs/dependencies.md) | What to install for the app and for every optional feature, versions and licenses |
| [Chrome](docs/chrome.md) | Connecting the extension, tab groups, what the agent can see |
| [Models](docs/models.md) | Direct connection and Harness, choosing a model, sessions and context |
| [Themes](docs/themes.md) | Changing the look and making your own theme |
| [Talking MCP](docs/mcp.md) | Controlling Talking from other AI clients |
| [Phone microphone](docs/microphone.md) | Wi-Fi and ADB setup, building the Android app |
| [Ubuntu desktop](docs/ubuntu.md) | Working in the virtual machine and how it is put together |
| [How Talking works](docs/how-it-works.md) | The action cycle, what limits the model, what data is sent |
| [Building and testing](native/README.md) | Build requirements, checks and the end-to-end test |
| [Roadmap](docs/roadmap.md) | What is ready and what comes next |

## Privacy

Speech is recognized on your computer by [GigaAM v4](https://github.com/salute-developers/GigaAM) on ONNX Runtime. Command text, window and page content, and screenshots of the selected window go to the model provider you choose. Do not use Talking with windows or pages that contain secrets. See [Access boundaries](docs/how-it-works.md#access-boundaries).

## Contributing

Issues and pull requests are welcome. Run [the checks](native/README.md#checks) before opening one, and report vulnerabilities as described in [Security](SECURITY.md).

## License

[MIT](LICENSE)
