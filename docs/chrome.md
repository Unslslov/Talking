[← Talking](../README.md)

# Chrome

Talking uses your open Google Chrome profile with its existing sign-ins. You need one profile with the extension connected.

1. In Talking, open Connections and press Register. This registers a local Native Messaging handler for the current Windows user.
2. In the profile you want to use, open `chrome://extensions` and turn on Developer mode. Click Load unpacked and select the `chrome_extension` folder from the project. If the extension is already installed, reload it.
3. In Chrome's extensions menu, open Talking, connect all sites and approve the general HTTP and HTTPS permission. You can disconnect it in the same place. Do not enable the extension in several profiles at once.
4. Press Check in Connections. In My Computer mode say "Open example.com and read the heading". You do not need to switch environments for websites.

Reload the unpacked extension after upgrading to 1.15.0. Talking now checks exact navigation targets inside the extension, the direction of scrolling and checkbox or radio state changes. A page that restores a control immediately leaves the result unconfirmed. Parallel Chrome tasks bind to a tab ID and its current document. They use independent DOM references, stop on a replaced document and never switch the ordinary planner’s active tab. Each write requires approval. Saved walkthroughs use the active website host, including a non-default port, without the URL path or query. Talking checks the page version between steps and avoids repeating a click on a form submission button.

For **Show only**, open the desired website in the active tab and leave it visible. Talking checks the active tab and document without activating or reloading a page. It matches the title to a Chrome window and reads the visible document through Windows UI Automation. If several Chrome windows share a title, make their titles distinct before asking. Switching tabs, reloading or scrolling the page clears the marker. Chrome markers expire after one minute.

Talking first looks for a tab that is already open. If the task concerns the page in front of you, it works right there. Otherwise it takes your tab of the same site, or finds one by its title. A new search goes to the tab of the previous search. Only when there is none does it open a new tab, in the background. It never brings a tab forward. In your player, chat or panel it works right there. A page you are reading is left alone, and another page of that site opens in a new tab. If a page holds text you have not finished, Talking does not leave it.

You can look at a tab while Talking works in it. When you type or click there yourself, it waits until you stop. To end the task, press Esc twice. If you close the tab, Talking asks what to do next. After a new session it forgets the tabs of the previous one, and they stay open. Chrome's internal pages, local files and pages the browser protects from extensions are not available. Some sites need a real user click, contain nested frames or stop working in the background.

Some buttons listen only to a real mouse. When an ordinary press changes nothing on the page, Talking presses once more the way a hand does, still in the background and without your mouse. For that the extension has the `debugger` permission, and Chrome shows a bar at the top saying that Talking is debugging the browser. The bar goes away after the press. An advertisement that covers the button is not pressed. If the site opens a new tab, your tab stays in front.

If a site does not open, a page freezes or a tab closes by itself, the task does not break off: Talking learns the reason and tries another way. When a site asks something in a window of its own, such as "Delete everything?", Talking answers no and tells the model what was asked. It answers yes only if your task is about exactly that.

Talking also points at an element to open what appears only under the mouse, and opens a site's own right-click menu. The menu of Chrome itself is not available.

Talking sees whether a page is playing something, so "Play the song…" ends only when it can be heard. Chrome does not let sound into a tab nobody has clicked yet, so Talking makes a real press there. If it still says that there is no sound, click anywhere in that tab. To allow it for good, press the icon to the left of the address, then **Site settings**, and set **Sound** to **Allow**.

To point something out on a page you have open, Talking does not use the extension. It looks at the Chrome window itself, for viewing only, and [draws over it](guide.md#how-talking-carries-out-commands). The text and image of that window go to the selected model.

The extension has a broad permission for websites, but its code handles only the tabs a task needs. Their titles, addresses without query parameters, visible text and page elements are sent to the selected model. During a task in Chrome the model also gets the title and address of the tab in front of you. When Talking looks for a tab, it gets the titles and addresses of the tabs that match. If it asks for the whole list, that is up to 20 of your open tabs. Private windows are never included. Harness may keep them in its history. Do not open pages with secrets through the agent, and keep confirmations on for mail and work services. If the extension is unavailable, the check fails. Talking does not switch to another profile.

## Chrome tab groups

To update the extension to 1.4.0, open `chrome://extensions` and press the round arrow on the Talking card. If Chrome asks for access to tab groups, approve it. Then check the connection in Connections. Later versions update themselves when a task needs Chrome.

In My Computer mode say "Open the Work tab group", "Collapse the Work tab group" or "Which tab groups are open in Chrome?". The extension matches the full name, ignoring case. A group that contains the active tab is not collapsed, so your current view stays as it is. If several groups share a name, Talking does not guess.

A closed saved group must be pinned to Chrome's bookmarks bar. Talking finds its button by name in the Windows interface, presses it without the shared mouse and checks the result through the extension. If there are several matches, it considers the position of the last active Chrome window. Chrome may switch to the opened group by itself. Talking does not gain control over the content of your own tabs in that group.
