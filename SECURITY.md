# Talking security

## Reporting a problem

If the Security tab offers a **Report a vulnerability** button, send a private report. Otherwise, ask the repository owner to arrange a private channel without publishing details of the problem. Include the Windows version, the commit hash, the expected and actual behavior, and steps to reproduce the problem with test data.

Remove real user commands, addresses, screenshots, keys, PINs and logs from your examples. Do not attach the contents of the Talking and TalkingMic folders from LocalAppData.

## Before you run it

- Leave confirmations on. Check the selected window, the address and the action before typing, paying, sending or deleting. The content of websites and documents can influence the model's reply.
- Start with a test window that has no personal data. The model provider may receive commands, interface text and window screenshots. Window mode limits the choice of target, but apps can open dialogs and change the focus.
- Use **Ctrl + Alt + F12** to request a stop, turn off listening and bring confirmations back. An action that has already started may finish.
- Turn on voice activation only where recording nearby speech is acceptable. Talking does not verify the speaker's identity.
- Connect only MCP clients you trust. Review code changes before approving them and rebuilding. Give the Chrome extension access only to the sites you need.

## Local files

Keep the keys of model services in Connections. In `account.yml`, specify only the names of environment variables. Do not commit `key.bin`, `key-*.bin`, `server.pem`, `signing.p12`, `signpass`, SSH keys, virtual machine images, speech recordings or backups. Check `git diff --cached` before you push. If a secret has entered the history, revoke it with the provider and replace it.
