[← Talking](../README.md)

# Chrome

Talking uses your open Google Chrome profile with its existing sign-ins. You need one profile with the extension connected.

1. In Talking, open Connections and press Register. This registers a local Native Messaging handler for the current Windows user.
2. In the profile you want to use, open `chrome://extensions` and turn on Developer mode. Click Load unpacked and select the `chrome_extension` folder from the project. If the extension is already installed, reload it.
3. In Chrome's extensions menu, open Talking, connect all sites and approve the general HTTP and HTTPS permission. You can disconnect it in the same place. Do not enable the extension in several profiles at once.
4. Press Check in Connections. In My Computer mode say "Open example.com and read the heading". You do not need to switch environments for websites.

Talking opens inactive tabs in your regular Chrome window. Selecting such a tab by hand passes control to you. After a new session the agent loses access to the tabs it opened earlier, but the tabs stay open. Chrome's internal pages, local files and pages the browser protects from extensions are not available. Some sites need a real user click, contain nested frames or stop working in the background.

To point something out on a page you have open, Talking does not use the extension. It looks at the Chrome window itself, for viewing only, and [draws over it](guide.md#how-talking-carries-out-commands). The text and image of that window go to the selected model.

The extension has a broad permission for websites, but its code handles only its own background tabs. The titles of Talking's tabs, their addresses without query parameters, visible text and page elements are sent to the selected model. Harness may keep them in its history. Do not open pages with secrets through the agent, and keep confirmations on for mail and work services. If the extension is unavailable, the check fails. Talking does not switch to another profile.

## Chrome tab groups

To update the extension to 1.3.0, open `chrome://extensions` and press the round arrow on the Talking card. If Chrome asks for access to tab groups, approve it. Then check the connection in Connections.

In My Computer mode say "Open the Work tab group", "Collapse the Work tab group" or "Which tab groups are open in Chrome?". The extension matches the full name, ignoring case. A group that contains the active tab is not collapsed, so your current view stays as it is. If several groups share a name, Talking does not guess.

A closed saved group must be pinned to Chrome's bookmarks bar. Talking finds its button by name in the Windows interface, presses it without the shared mouse and checks the result through the extension. If there are several matches, it considers the position of the last active Chrome window. Chrome may switch to the opened group by itself. Talking does not gain control over the content of your own tabs in that group.
