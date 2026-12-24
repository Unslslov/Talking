[← Talking](../README.md)

# Models

## Connecting to a model

Only a connection to a model is required. There are two ways to get one:

1. **Direct.** Open Connections, choose a service and save its key. WSL and Harness are not needed. The free model works without a key if you select Direct in Settings.
2. **Through Harness in WSL.** This is the default for the three built-in models when no OpenCode key is saved.

Everything else is optional: the extension for websites in Chrome, the [speech model](guide.md#speech-recognition) for voice, a virtual machine for the Ubuntu environment, and Talking Mic or ADB for a phone microphone. Check components shows what was found and what each part is for.

## Keys and services

Talking works with keys of OpenCode, OpenAI, Anthropic, Google Gemini, DeepSeek, OpenRouter, xAI, Groq, Mistral and Ollama Cloud. If the beginning of a key shows which service it belongs to, the service is selected for you. You can save keys of several services and switch between their models. Windows encrypts the keys for your account, and they are stored in `%LOCALAPPDATA%\Talking`. Each key is sent only to its own service.

**Find my keys** looks for keys you already use in other programs: the credentials of DeepSeek Harness (`~/.dsh`) and the sign-in file of OpenCode, both in Windows and in Ubuntu on WSL2, and variables of Windows such as `OPENAI_API_KEY`. First it only shows the services and where each key was found. **Add keys** checks them and saves copies. Keys that are already in Talking are not replaced, and the other programs are not changed. The keys themselves are never shown and are not sent anywhere but to their own services. Subscriptions you sign in to without a key cannot be moved.

**Your own server** is any other address with the OpenAI protocol (`/chat/completions`), for example Ollama at `http://localhost:11434/v1` or LM Studio at `http://localhost:1234/v1`. The key can be left empty if the server does not need one. Without https, only addresses on this computer and in your home network are accepted.

Every service has its own prices, limits and rules for data. Talking sends many requests during a task, so check the price of a model first. A model must follow instructions precisely: small local models may fail at longer tasks. If a model does not accept images, Talking works from the elements of the window.

## Choosing a model

Click the coin with the model name in the input field. Scroll through the coins with the wheel, use the arrow keys or click one, then press Enter to select. Three models of OpenCode are built in. The models of every service with a saved key are added to them, and these work only directly, without Harness. In a long list, type a part of the name or the service in the search field. If your own server does not list a model, type its exact name there. Models that do not hold a dialogue, such as those for images or sound, are not shown. From OpenCode, GPT, Gemini, Grok and Muse are not shown either, because they need a different exchange format there.

For known models Talking downloads an icon from the developer's official website and keeps it in `%LOCALAPPDATA%\Talking\logos`. Without an icon the coin shows letters. You can set your own image of up to 2 MB or go back to the standard one.

## How the model is called

The Harness session in Ubuntu on WSL2 is created when you turn on the microphone or send the first request. Starting the app again shows the window that is already open. New session begins a clean dialogue. Clearing the journal removes only the entries on screen, and Harness keeps the history of previous sessions.

When Talking connects through Harness, text and images from all modes share one session through `dsh acp`. DeepSeek V4.1 Flash and MiMo-V2.6-Flash · Go use OpenCode Go. MiMo-V2.6-Flash Free uses OpenCode Zen, which has a separate limit. After a 429 error Talking does not switch to a paid model automatically. Changing the model starts a new session.

After a reply, the journal shows how much of the context is used according to Harness. At 50% of the context window the built-in `compaction-basic` compresses old history and keeps the latest messages. This takes an extra request to the model. It does not extend the life of the temporary VM or the browser profile. Harness needs its CLI installed in Ubuntu and valid credentials. The Harness window can be closed.
