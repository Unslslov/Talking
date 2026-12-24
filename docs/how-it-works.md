[← Talking](../README.md)

# How Talking works

## What limits the model

The model may reason and plan more broadly than Talking allows, but it controls the computer only through the actions built into the app. If there is no suitable action, the model cannot carry out its plan directly, even when it knows the solution.

```text
Voice or text command
      ↓
Talking sends the request and the current state
      ↓
The model returns JSON with one action or a series of up to 8
      ↓
Talking checks restrictions and asks for confirmation if needed
      ↓
Talking performs the action
      ↓
The new state goes back to the model
```

With a direct connection, Talking does not wait for the closing bracket of a Windows series. It reads the reply as it arrives and starts a step as soon as that step is complete:

```text
Before:  [writes 1, 2, 3] → [step 1] → [step 2] → [step 3]
Now:     [writes 1][writes 2][writes 3]
                  → [step 1] → [step 2] → [step 3]
```

This helps most with long series. A single step takes about the same time as before.

The cycle repeats until the model returns `done`, the task is stopped or the steps run out. An ordinary question is answered right away, without this cycle.

| Capability | Current implementation |
| --- | --- |
| Reasoning and planning | Depends on the selected model |
| Controlling Windows | Finding and starting programs, choosing windows, elements and fields, pointer, scrolling, dragging, typing and keys, drawing on the screen. Ctrl, Shift and Alt shortcuts work only with Own mouse turned off |
| Working with files | In Windows through program interfaces and the agent terminal, in Ubuntu through programs and the terminal |
| PowerShell | In the [agent terminal](#the-agent-terminal), as a separate Windows user, up to 3 minutes per command. Your own terminal windows, the Run window, Start search and the terminal inside VS Code can be read, but nothing is entered there |
| Bash | Only inside the temporary virtual Ubuntu, up to 25 seconds per command |
| Internet | Through the extension in your Chrome. The virtual Ubuntu has no outbound access |
| Controlling the browser | Your open tabs that a task needs, and its own background tabs. Tabs are not brought forward. Tab groups can be listed, expanded and collapsed |
| Talking source code | Files from `list_sources`, one fragment at a time after review |
| Task length | Up to 350 steps |
| Harness tools | Terminal, files, web, skills and subagents are disabled in `account.yml`. Harness runs in read-only mode |
| Adding new tools | The model cannot add them itself. Talking works as an MCP server but does not connect to other servers |

### Protection from other people's text

A page, a letter or a message may hold an order for the agent ("prompt injection"). The model is told not to follow it, but a model can be fooled, so the limits are in the code:

- **Commands.** Talking does not type, paste or press keys in a terminal of Windows. It recognizes the usual ones by the window: PowerShell, CMD, Windows Terminal, PowerShell ISE and others. A terminal inside an editor is recognized in programs made like VS Code. In the address bar of a folder a command with arguments is refused. A file that is itself a script can still be opened by a double click.
- **From the browser to the computer.** When a task that has read pages in Chrome wants to work with files or programs of this computer, or to run a command, Talking asks once. The answer holds until the task ends. After a refusal the task goes on with websites only.
- **What a button does.** If its words do not tell, a [separate request](guide.md#how-talking-carries-out-commands) judges it before the press. The page is shown to it as data, and its answer can only add a question.
- **Sending and deleting.** Talking asks everywhere except the places you have allowed. The list is **Settings → Where Talking acts without asking**, and the agent has no tool to change it. An entry is one exact host or one program: `discord.com` does not cover `cdn.discord.com`. Browsers and Explorer cannot be allowed as a whole. Payments and access are always asked about.
- **Memory.** A new hint is checked by a separate request to the model that sees only the hint, not the page. Advice to allow, send, pay, run something or open an address is not kept. Without an answer nothing is kept. Every new hint has a **Forget** button in the journal.

An allowed place is trust in everyone who writes there. If a stranger can write to you on that site, their message may hold an order too.

### The agent terminal

Commands of the agent run as a separate Windows user, `TalkingAgent`. Windows enforces its limits, so they hold whatever the model has been told:

- It has no internet: a rule of Windows Firewall blocks everything this user sends out.
- It does not see your personal files. A task names a folder, and until the task ends the user may read, change and add files there. To delete or rename, it asks you once for that folder, and the answer holds until the task ends. Deleted files do not go to the Recycle Bin. With **Settings → Forbid deleting files** it cannot do this at all. Drives as a whole, Windows, program folders, `AppData`, folders with keys such as `.ssh` and folders of a user that begin with a dot, such as `.config` or `.codex`, are never given.
- It cannot see your windows or the clipboard, and everything it has started ends with the command.

Changing includes emptying: a file can be overwritten, and Talking does not keep copies. Use a folder under version control for work that matters. `git commit` needs the permission to delete, because Git renames its own files. Programs installed only for your user are not available either. Files outside your profile that every user of the computer may read stay readable.

To turn it on, open **Connections → Agent terminal** and press **Set up**. Windows asks for an administrator once, because a user and a firewall rule are created by the script [`native/sandbox.ps1`](../native/sandbox.ps1). Then Talking tries to delete a file, read a private one, write outside its folder and go online as this user. If any of that works, the terminal stays off. **Remove** deletes the user, its files and the rule.

No confirmations removes only the requests to approve actions. The pause before sending and deleting, the set of actions, the step limit and the restrictions from Settings all remain, and changes to settings and source files through MCP still need a review. In Chrome, the ban on sending messages applies, and the ban on starting programs closes the agent terminal from there too.

## Speed

The journal shows how long each action and each model reply took. Skydive streams continuous screen video and audio to a specialized model. Talking also watches the window continuously, but its model receives separate frames and answers step by step, so speed depends mostly on the model's response time. A direct connection is usually faster than Harness: it turns off long reasoning where the server allows it, and starts an action before the reply has finished.

## Access boundaries

The command text, the action history of the current task and the text of elements or pages are sent to the selected provider, either directly or through Harness. Harness may store history in WSL. Do not select windows with secrets or give access to sensitive pages. The provider's subscription may have limits. The `account.yml` file gives access to the standard DSH credential store without copying passwords. The working Web profile is not changed.

In the browser, reading Talking's tabs and interacting with forms and buttons needs confirmation unless No confirmations is on.

Window mode works through UI Automation. Consent is needed before any content is sent for the first time. Invoke, SelectionItem, Toggle, ExpandCollapse and SetValue are supported. SetValue replaces the entire content of a field. Do not change the selected window until the action is complete. An app may open a dialog or switch the focus by itself. Graphics canvases, games, some editors and elevated windows may be unavailable. With Own mouse on, the virtual pointer and input work too. The shared mouse is never used in this mode.
