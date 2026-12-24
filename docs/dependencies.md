[← Talking](../README.md)

# Dependencies

Only the first table is required. Everything else is for a single feature, and Talking works without it. **Check components** in Connections shows what was found.

## To build and run Talking

| Dependency | Version | What for |
| --- | --- | --- |
| Windows | 10 or 11, 64-bit | |
| [Git](https://git-scm.com/downloads/win) | any recent | Getting the source code |
| [Node.js](https://nodejs.org) with npm | 22.12 or later | Building the interface |
| [Rust](https://rustup.rs) for MSVC | 1.92 or later | Building the app |
| [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) | the "Desktop development with C++" workload with the Windows SDK | Linking the app |
| [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) | any recent, usually already in Windows | Showing the interface |
| A model | a key of any [supported service](models.md#keys-and-services), your own server, or the free model without a key | Planning the actions |

Rust and JavaScript libraries are downloaded during the build. Their exact versions are in [Cargo.lock](../native/Cargo.lock) and [package-lock.json](../native/package-lock.json).

## Voice

| Dependency | Version | How to get it |
| --- | --- | --- |
| [GigaAM v4](https://github.com/salute-developers/GigaAM), the speech model | [ONNX files for streaming, int8](https://huggingface.co/Tdhdcd/gigaam-v4-rnnt-stream-int8-onnx) | **Download** in Connections |
| [ONNX Runtime](https://onnxruntime.ai) with DirectML | [1.24.4](https://pypi.org/project/onnxruntime-directml/1.24.4/) | Downloaded together with the model |
| [Microsoft Visual C++ Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe) | 2015–2022 or later, x64 | Required by ONNX Runtime. Many programs have already installed it, so install it if Talking reports that ONNX Runtime did not start |
| A video card with DirectX 12 | Windows 10 version 1903 or later | Optional: the processor is enough |
| [Hex](https://github.com/anomalyco/hex/releases) | 3.9.1 or later | Optional, for [Whisper and other models](guide.md#hex) |

## Chrome

Google Chrome and the extension from the `chrome_extension` folder. See [Chrome](chrome.md).

## Phone microphone

| Dependency | Version | What for |
| --- | --- | --- |
| Android | 8 or later over Wi-Fi, 11 or later over ADB | |
| Ubuntu on WSL2 with JDK 17, OpenSSL, Android SDK Platform 35 and Build Tools 35.0.0 | | Building Talking Mic for Wi-Fi |
| [scrcpy for Windows](https://github.com/Genymobile/scrcpy/releases/tag/v5.0.1) | exactly 5.0.1, 64-bit | ADB. Unpack it to `bin\scrcpy-win64-v5.0.1` |

See [Phone microphone](microphone.md).

## Ubuntu desktop

- WSL2 with Ubuntu, access to `/dev/kvm`, and `qemu-system-x86_64`, `ssh`, `python3` and `bash` inside it
- your own Ubuntu 24.04 image with Python, Xvfb, D-Bus, Tesseract (English and Russian), xdotool, wl-clipboard, ShojiWM and NVIDIA/NOCA

The image is not in the repository, and its setup is not automated. See [Ubuntu](ubuntu.md#integration-details).

## Harness

WSL2 with Ubuntu, Node.js inside it, a configured [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) CLI (`dsh`) and the credentials of the provider. It is needed only if you do not use a direct connection. See [Models](models.md).

## Checks for developers

The [checks](../native/README.md#checks) also need Python for Windows with the standard library, and the voice, phone, WSL and Ubuntu components above for the tests that use them.

## Licenses

Talking is under the [MIT license](../LICENSE). Other components keep their own:

| Component | License |
| --- | --- |
| GigaAM and its ONNX files, ONNX Runtime, Hex, DeepSeek Harness | MIT |
| scrcpy | Apache 2.0 |
| Onest, the font of the interface | SIL Open Font License 1.1 |
| Lucide, the icons | ISC |
| Sounds: [UI SFX](https://github.com/romainsimon/uisfx), and coins and chips by [Kenney](https://kenney.nl). The sound of the opening is the Cinematic "Success" of UI SFX, continued with its own synthesizer | CC0 1.0 |

The license files of ONNX Runtime and its parts are unpacked next to it, in `%LOCALAPPDATA%\Talking\speech`. The licenses of the libraries are given in their packages.
