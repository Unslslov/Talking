[← Talking](../README.md)

# Models

## Connecting to a model

Only a connection to a model is required. There are two ways to get one:

1. **Direct.** Open Connections and save an OpenCode key. Windows encrypts it for your account and stores it as `key.bin` in `%LOCALAPPDATA%\Talking`. WSL and Harness are not needed. The free model works without a key if you select Direct in Settings.
2. **Through Harness in WSL.** This is the default when no key is saved.

Everything else is optional: the extension for websites in Chrome, `bin\hex.exe` for voice, a virtual machine for the Ubuntu environment, and Talking Mic or ADB for a phone microphone. Check components shows what was found and what each part is for.

## Choosing a model

Click the coin with the model name in the input field. Scroll through the coins with the wheel, use the arrow keys or click one, then press Enter to select. Three models are built in. If an OpenCode key is saved in Connections, the list also includes OpenCode Go models, which work only directly, without Harness. Models that need a different exchange format (GPT, Gemini, Grok, Muse) are not shown.

For known models Talking downloads an icon from the developer's official website and keeps it in `%LOCALAPPDATA%\Talking\logos`. Without an icon the coin shows letters. You can set your own image of up to 2 MB («Своё изображение») or go back to the standard one («Вернуть обычное»).

## How the model is called

The Harness session in Ubuntu on WSL2 is created when you turn on the microphone or send the first request. Starting the app again shows the window that is already open. New session begins a clean dialogue. Clearing the journal removes only the entries on screen, and Harness keeps the history of previous sessions.

When Talking connects through Harness, text and images from all modes share one session through `dsh acp`. DeepSeek V4.1 Flash and MiMo-V2.6-Flash · Go use OpenCode Go. MiMo-V2.6-Flash Free uses OpenCode Zen, which has a separate limit. After a 429 error Talking does not switch to a paid model automatically. Changing the model starts a new session.

After a reply, the journal shows how much of the context is used according to Harness. At 50% of the context window the built-in `compaction-basic` compresses old history and keeps the latest messages. This takes an extra request to the model. It does not extend the life of the temporary VM or the browser profile. Harness needs its CLI installed in Ubuntu and valid credentials. The Harness window can be closed.
